package db

import (
	"context"
	"fmt"
	"regexp"
	"strconv"
	"strings"
	"unicode"

	"golang.org/x/text/unicode/norm"
)

type APIError struct {
	Status  int
	Message string
}

func (e *APIError) Error() string { return e.Message }

type LoginResult struct {
	Token    string `json:"token"`
	PlayerID string `json:"playerId"`
	Nickname string `json:"nickname"`
}

var (
	usernameRe  = regexp.MustCompile(`^[a-zA-Z0-9_]{3,16}$`)
	emailRe     = regexp.MustCompile(`^[^\s@]+@[^\s@]+\.[^\s@]+$`)
	reservedRe  = regexp.MustCompile(`(?i)^(server|servidor|system|sistema|admin|administrator|administrador|gm|gamemaster|moderator|moderador|staff|support|suporte)$`)
	lookalikeMap = func() map[rune]rune {
		groups := map[rune]string{
			'a': "аАΑαᴀ", 'b': "вВΒ", 'c': "сС", 'd': "ԁᴅ", 'e': "еЕΕεᴇ",
			'f': "ꜰ", 'g': "ɡɢ", 'h': "нНһΗ", 'i': "іІӏӀΙιıɪ", 'j': "јЈ",
			'k': "кКΚκ", 'm': "мМΜᴍ", 'n': "пΝηɴ", 'o': "оОΟοᴏ",
			'p': "рРΡρᴘ", 'r': "ʀ", 's': "ѕЅꜱ", 't': "тТΤτᴛ", 'u': "υᴜ",
			'v': "νѵᴠ", 'x': "хХΧχ", 'y': "уУүҮΥʏ", 'z': "Ζ",
		}
		m := make(map[rune]rune)
		for to, from := range groups {
			for _, r := range from {
				m[r] = to
			}
		}
		return m
	}()
)

func IsReservedNick(nick string) bool {
	nfkd := norm.NFKD.String(nick)
	var b strings.Builder
	for _, r := range nfkd {
		if unicode.Is(unicode.Mn, r) || unicode.Is(unicode.Me, r) || unicode.Is(unicode.Mc, r) || unicode.Is(unicode.Cf, r) {
			continue
		}
		switch r {
		case '\u115f', '\u1160', '\u3164', '\uffa0':
			continue
		}
		if mapped, ok := lookalikeMap[r]; ok {
			b.WriteRune(mapped)
		} else {
			b.WriteRune(r)
		}
	}
	return reservedRe.MatchString(strings.TrimSpace(b.String()))
}

func ValidateCredentials(username, password, email string) error {
	if !usernameRe.MatchString(username) {
		return &APIError{Status: 400, Message: "username must be 3-16 chars: letters, digits, underscore"}
	}
	if len(password) < 6 || len(password) > 64 {
		return &APIError{Status: 400, Message: "password must be 6-64 characters"}
	}
	if email != "" {
		em := strings.TrimSpace(email)
		if len(em) > 255 || !emailRe.MatchString(em) {
			return &APIError{Status: 400, Message: "email must be a valid address"}
		}
	}
	return nil
}

func (d *DB) RegisterAccount(ctx context.Context, username, password, email string) (*LoginResult, error) {
	if IsReservedNick(username) {
		return nil, &APIError{Status: 400, Message: "username not allowed"}
	}
	pwHash, err := HashPassword(password)
	if err != nil {
		return nil, err
	}
	token := GenerateToken()
	accPw := GenerateToken()[:12]
	accEmail := strings.TrimSpace(email)
	if accEmail == "" {
		accEmail = fmt.Sprintf("%s@webclient.local", username)
	}

	tx, err := d.Pool.Begin(ctx)
	if err != nil {
		return nil, err
	}
	defer func() { _ = tx.Rollback(ctx) }()

	var exists int
	if err := tx.QueryRow(ctx, `SELECT 1 FROM account_api_credentials WHERE username=$1`, username).Scan(&exists); err == nil {
		return nil, &APIError{Status: 409, Message: "username already registered"}
	}
	if err := tx.QueryRow(ctx, `SELECT 1 FROM accounts WHERE username=$1`, username).Scan(&exists); err == nil {
		return nil, &APIError{Status: 409, Message: "username already registered"}
	}
	if _, err := tx.Exec(ctx, `INSERT INTO account_api_credentials (username, password_hash) VALUES ($1, $2)`, username, pwHash); err != nil {
		return nil, err
	}
	var pid int64
	var nick string
	err = tx.QueryRow(ctx, `
		INSERT INTO accounts (username, password, nickname, email, token, gold, cash, access_level)
		VALUES ($1, $2, $3, $4, $5, 25000, 5000, 0)
		RETURNING player_id, nickname`,
		username, accPw, username, accEmail, StoredToken(token)).Scan(&pid, &nick)
	if err != nil {
		return nil, err
	}
	if err := tx.Commit(ctx); err != nil {
		return nil, err
	}
	return &LoginResult{Token: token, PlayerID: strconv.FormatInt(pid, 10), Nickname: nick}, nil
}

func (d *DB) LoginAccount(ctx context.Context, username, password string) (*LoginResult, error) {
	var storedHash string
	err := d.Pool.QueryRow(ctx, `SELECT password_hash FROM account_api_credentials WHERE username=$1`, username).Scan(&storedHash)
	if err != nil {
		return nil, &APIError{Status: 401, Message: "invalid username or password"}
	}
	if !VerifyPassword(password, storedHash) {
		return nil, &APIError{Status: 401, Message: "invalid username or password"}
	}
	if NeedsRehash(storedHash) {
		if newHash, err := HashPassword(password); err == nil {
			_, _ = d.Pool.Exec(ctx, `UPDATE account_api_credentials SET password_hash=$1, updated_at=now() WHERE username=$2`, newHash, username)
		}
	}
	token := GenerateToken()
	var pid int64
	var nick string
	err = d.Pool.QueryRow(ctx, `UPDATE accounts SET token=$1 WHERE username=$2 RETURNING player_id, nickname`, StoredToken(token), username).Scan(&pid, &nick)
	if err != nil {
		return nil, &APIError{Status: 401, Message: "invalid username or password"}
	}
	return &LoginResult{Token: token, PlayerID: strconv.FormatInt(pid, 10), Nickname: nick}, nil
}
