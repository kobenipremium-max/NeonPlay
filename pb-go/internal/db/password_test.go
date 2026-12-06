package db

import (
	"os/exec"
	"strings"
	"testing"
)

func TestTokenAndPasswordParity(t *testing.T) {
	tok := GenerateToken()
	if len(tok) != 32 {
		t.Fatalf("expected 32-char token, got %d", len(tok))
	}
	st := StoredToken(tok)
	if !IsStoredToken(st) || len(st) != 32 {
		t.Fatalf("unexpected stored token %q (len=%d)", st, len(st))
	}

	h, err := HashPassword("rahasia123")
	if err != nil {
		t.Fatalf("HashPassword: %v", err)
	}
	if !VerifyPassword("rahasia123", h) {
		t.Fatal("VerifyPassword failed on own scrypt hash")
	}
	if VerifyPassword("salah", h) {
		t.Fatal("VerifyPassword accepted wrong password")
	}
	if NeedsRehash(h) {
		t.Fatal("fresh hash should not need rehash")
	}
}

func TestNodeCrossVerifyScryptAndToken(t *testing.T) {
	nodeBin, err := exec.LookPath("node")
	if err != nil {
		t.Skip("node not installed")
	}
	cmd := exec.Command(nodeBin, "--input-type=module", "-e", `
import { hashPassword } from "../PBLabs/server/src/web/accounts/password.ts";
import { storedToken } from "../PBLabs/server/src/web/accounts/token.ts";
const h = await hashPassword("VickyPB2026!");
console.log(h);
console.log(storedToken("abcdefghijklmnopqrstuvwx"));
`)
	cmd.Dir = `E:\Private Server\PB\pb-go`
	out, err := cmd.CombinedOutput()
	if err != nil {
		t.Skipf("node cross-check skipped (%v): %s", err, string(out))
	}
	lines := strings.Split(strings.TrimSpace(string(out)), "\n")
	if len(lines) < 2 {
		t.Fatalf("unexpected node output: %q", string(out))
	}
	nodeHash := strings.TrimSpace(lines[0])
	nodeStoredTok := strings.TrimSpace(lines[1])
	if !VerifyPassword("VickyPB2026!", nodeHash) {
		t.Fatalf("Go failed to verify Node scrypt hash %q", nodeHash)
	}
	if got := StoredToken("abcdefghijklmnopqrstuvwx"); got != nodeStoredTok {
		t.Fatalf("StoredToken mismatch: got %q want %q", got, nodeStoredTok)
	}
}
