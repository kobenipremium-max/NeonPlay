package ticket

import (
	"bytes"
	"os/exec"
	"strings"
	"testing"
	"time"
)

func TestSecretFromEnv(t *testing.T) {
	if got := SecretFromEnv("0a1b2c3d"); !bytes.Equal(got, []byte{0x0a, 0x1b, 0x2c, 0x3d}) {
		t.Fatalf("expected hex bytes, got %x", got)
	}
	if got := SecretFromEnv("abc"); !bytes.Equal(got, []byte("abc")) {
		t.Fatalf("expected utf8 bytes for odd-len hex, got %x", got)
	}
	if got := SecretFromEnv("my-secret-key"); !bytes.Equal(got, []byte("my-secret-key")) {
		t.Fatalf("expected utf8 bytes, got %s", got)
	}
}

func TestSignalAndEnterTicketRoundTrip(t *testing.T) {
	sec := SecretFromEnv("deadbeefcafebabe1122334455667788")
	now := time.Unix(1700000000, 0)
	tok := MintSignalTicket(sec, "101005-2401004", 3, 998877, SignalTTL, now)
	st, err := ReadSignalTicket(sec, tok, now.Add(10*time.Second))
	if err != nil {
		t.Fatalf("ReadSignalTicket failed: %v", err)
	}
	if st.Key != "101005-2401004" || st.Slot != 3 || st.PlayerID != 998877 {
		t.Fatalf("unexpected claims: %+v", st)
	}
	if _, err := ReadSignalTicket(sec, tok, now.Add(SignalTTL+time.Second)); err != ErrExpired {
		t.Fatalf("expected ErrExpired, got %v", err)
	}
	if _, err := ReadSignalTicket([]byte("wrong"), tok, now); err != ErrBadTicket {
		t.Fatalf("expected ErrBadTicket, got %v", err)
	}
	// Enter ticket must not parse as signal ticket and vice versa
	et := MintEnterTicket(sec, 42, EnterTTL, now)
	if _, err := ReadSignalTicket(sec, et, now); err != ErrBadTicket {
		t.Fatalf("enter ticket accepted as signal ticket: %v", err)
	}
	pid, err := ReadEnterTicket(sec, et, now)
	if err != nil || pid != 42 {
		t.Fatalf("ReadEnterTicket failed: pid=%d err=%v", pid, err)
	}
}

func TestNodeCrossVerifyTicket(t *testing.T) {
	nodeBin, err := exec.LookPath("node")
	if err != nil {
		t.Skip("node not installed")
	}
	cmd := exec.Command(nodeBin, "--input-type=module", "-e", `
import { setSignalTicketSecret, mintSignalTicket } from "../PBLabs/server/src/web/signalTicket.ts";
setSignalTicketSecret(Buffer.from("deadbeefcafebabe1122334455667788", "hex"));
console.log(mintSignalTicket("101005-2401004", 5, 1234567n, 3600000, 1700000000000));
`)
	cmd.Dir = `E:\Private Server\PB\pb-go`
	out, err := cmd.CombinedOutput()
	if err != nil {
		t.Skipf("node cross-check skipped (%v): %s", err, string(out))
	}
	tok := strings.TrimSpace(string(out))
	sec := SecretFromEnv("deadbeefcafebabe1122334455667788")
	st, err := ReadSignalTicket(sec, tok, time.Unix(1700000100, 0))
	if err != nil {
		t.Fatalf("Go failed to verify Node-minted ticket %q: %v", tok, err)
	}
	if st.Key != "101005-2401004" || st.Slot != 5 || st.PlayerID != 1234567 {
		t.Fatalf("claims mismatch: %+v", st)
	}
}
