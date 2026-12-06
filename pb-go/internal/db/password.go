package db

import (
	"crypto/rand"
	"crypto/sha256"
	"crypto/subtle"
	"encoding/base64"
	"fmt"
	"strconv"
	"strings"

	"golang.org/x/crypto/bcrypt"
	"golang.org/x/crypto/scrypt"
	"golang.org/x/text/unicode/norm"
)

const (
	scryptN      = 16384
	scryptR      = 8
	scryptP      = 5
	scryptKeyLen = 32
	storedPrefix = "h:"
)

// GenerateToken returns 24 random bytes encoded as 32-char standard base64 (matches token.ts).
func GenerateToken() string {
	b := make([]byte, 24)
	_, _ = rand.Read(b)
	return base64.StdEncoding.EncodeToString(b)
}

// StoredToken computes "h:" + base64url(sha256(token))[:30] = 32 chars.
func StoredToken(token string) string {
	sum := sha256.Sum256([]byte(token))
	enc := base64.RawURLEncoding.EncodeToString(sum[:])
	if len(enc) > 30 {
		enc = enc[:30]
	}
	return storedPrefix + enc
}

func IsStoredToken(v string) bool {
	return strings.HasPrefix(v, storedPrefix)
}

func HashPassword(pw string) (string, error) {
	salt := make([]byte, 16)
	if _, err := rand.Read(salt); err != nil {
		return "", err
	}
	nrm := norm.NFKC.String(pw)
	key, err := scrypt.Key([]byte(nrm), salt, scryptN, scryptR, scryptP, scryptKeyLen)
	if err != nil {
		return "", err
	}
	return fmt.Sprintf("scrypt$%d$%d$%d$%s$%s",
		scryptN, scryptR, scryptP,
		base64.RawURLEncoding.EncodeToString(salt),
		base64.RawURLEncoding.EncodeToString(key),
	), nil
}

func VerifyPassword(pw, stored string) bool {
	if strings.HasPrefix(stored, "$2") {
		return bcrypt.CompareHashAndPassword([]byte(stored), []byte(pw)) == nil
	}
	parts := strings.Split(stored, "$")
	if len(parts) != 6 || parts[0] != "scrypt" || parts[4] == "" || parts[5] == "" {
		return false
	}
	n, errN := strconv.Atoi(parts[1])
	r, errR := strconv.Atoi(parts[2])
	p, errP := strconv.Atoi(parts[3])
	if errN != nil || errR != nil || errP != nil {
		return false
	}
	if n < 1024 || n > (1<<20) || r < 1 || r > 32 || p < 1 || p > 16 {
		return false
	}
	salt, errS := base64.RawURLEncoding.DecodeString(parts[4])
	want, errW := base64.RawURLEncoding.DecodeString(parts[5])
	if errS != nil || errW != nil || len(want) == 0 {
		return false
	}
	nrm := norm.NFKC.String(pw)
	got, err := scrypt.Key([]byte(nrm), salt, n, r, p, len(want))
	if err != nil {
		return false
	}
	return len(got) == len(want) && subtle.ConstantTimeCompare(got, want) == 1
}

func NeedsRehash(stored string) bool {
	parts := strings.Split(stored, "$")
	if len(parts) < 4 || parts[0] != "scrypt" {
		return true
	}
	n, _ := strconv.Atoi(parts[1])
	r, _ := strconv.Atoi(parts[2])
	p, _ := strconv.Atoi(parts[3])
	return n != scryptN || r != scryptR || p != scryptP
}
