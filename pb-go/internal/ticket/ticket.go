package ticket

import (
	"crypto/hmac"
	"crypto/rand"
	"crypto/sha256"
	"encoding/base64"
	"encoding/hex"
	"errors"
	"fmt"
	"regexp"
	"strconv"
	"strings"
	"time"
)

const (
	SignalTTL = 3 * time.Hour
	EnterTTL  = 12 * time.Hour
)

var (
	hexSecretRe    = regexp.MustCompile(`^[0-9a-fA-F]+$`)
	signalClaimsRe = regexp.MustCompile(`^([0-9a-f]{1,8}-[0-9a-f]{1,8})\.(\d{1,2})\.(\d{1,20})\.(\d{1,12})$`)
	enterClaimsRe  = regexp.MustCompile(`^enter\.(\d{1,20})\.(\d{1,12})$`)

	ErrBadTicket = errors.New("bad ticket")
	ErrExpired   = errors.New("expired ticket")
)

type SignalTicket struct {
	Key      string
	Slot     int
	PlayerID int64
	ExpMs    int64
}

// SecretFromEnv matches signalTicket.ts fromEnv(): even-length hex is decoded as hex, otherwise UTF-8 bytes.
func SecretFromEnv(s string) []byte {
	if s == "" {
		return nil
	}
	if hexSecretRe.MatchString(s) && len(s)%2 == 0 {
		if b, err := hex.DecodeString(s); err == nil && len(b) > 0 {
			return b
		}
	}
	return []byte(s)
}

func RandomSecret() []byte {
	b := make([]byte, 32)
	_, _ = rand.Read(b)
	return b
}

func signBody(secret []byte, bodyB64 string) []byte {
	mac := hmac.New(sha256.New, secret)
	_, _ = mac.Write([]byte(bodyB64))
	return mac.Sum(nil)
}

func mint(secret []byte, claims string, ttl time.Duration, now time.Time) string {
	expSec := (now.UnixMilli() + ttl.Milliseconds()) / 1000
	body := base64.RawURLEncoding.EncodeToString([]byte(fmt.Sprintf("%s.%d", claims, expSec)))
	sig := base64.RawURLEncoding.EncodeToString(signBody(secret, body))
	return body + "." + sig
}

func open(secret []byte, token string) (string, error) {
	if len(token) == 0 || len(token) > 256 {
		return "", ErrBadTicket
	}
	parts := strings.Split(token, ".")
	if len(parts) != 2 || parts[0] == "" || parts[1] == "" {
		return "", ErrBadTicket
	}
	gotSig, err := base64.RawURLEncoding.DecodeString(parts[1])
	if err != nil {
		return "", ErrBadTicket
	}
	wantSig := signBody(secret, parts[0])
	if !hmac.Equal(gotSig, wantSig) {
		return "", ErrBadTicket
	}
	bodyBytes, err := base64.RawURLEncoding.DecodeString(parts[0])
	if err != nil {
		return "", ErrBadTicket
	}
	return string(bodyBytes), nil
}

func MintSignalTicket(secret []byte, key string, slot int, playerID int64, ttl time.Duration, now time.Time) string {
	if ttl <= 0 {
		ttl = SignalTTL
	}
	return mint(secret, fmt.Sprintf("%s.%d.%d", key, slot, playerID), ttl, now)
}

func ReadSignalTicket(secret []byte, token string, now time.Time) (*SignalTicket, error) {
	raw, err := open(secret, token)
	if err != nil {
		return nil, err
	}
	m := signalClaimsRe.FindStringSubmatch(raw)
	if m == nil {
		return nil, ErrBadTicket
	}
	slot, err := strconv.Atoi(m[2])
	if err != nil {
		return nil, ErrBadTicket
	}
	pid, err := strconv.ParseInt(m[3], 10, 64)
	if err != nil {
		return nil, ErrBadTicket
	}
	expSec, err := strconv.ParseInt(m[4], 10, 64)
	if err != nil {
		return nil, ErrBadTicket
	}
	expMs := expSec * 1000
	if expMs <= now.UnixMilli() {
		return nil, ErrExpired
	}
	return &SignalTicket{Key: m[1], Slot: slot, PlayerID: pid, ExpMs: expMs}, nil
}

func MintEnterTicket(secret []byte, playerID int64, ttl time.Duration, now time.Time) string {
	if ttl <= 0 {
		ttl = EnterTTL
	}
	return mint(secret, fmt.Sprintf("enter.%d", playerID), ttl, now)
}

func ReadEnterTicket(secret []byte, token string, now time.Time) (int64, error) {
	raw, err := open(secret, token)
	if err != nil {
		return 0, err
	}
	m := enterClaimsRe.FindStringSubmatch(raw)
	if m == nil {
		return 0, ErrBadTicket
	}
	pid, err := strconv.ParseInt(m[1], 10, 64)
	if err != nil {
		return 0, ErrBadTicket
	}
	expSec, err := strconv.ParseInt(m[2], 10, 64)
	if err != nil {
		return 0, ErrBadTicket
	}
	if expSec*1000 <= now.UnixMilli() {
		return 0, ErrExpired
	}
	return pid, nil
}
