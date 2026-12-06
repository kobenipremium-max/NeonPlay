package matchudp

import (
	"encoding/hex"
	"encoding/json"
	"math"
	"os"
	"path/filepath"
	"testing"
)

type matchVectors struct {
	Actions            string `json:"actions"`
	C2SDatagram        string `json:"c2sDatagram"`
	CSharpDecodedPlain string `json:"csharpDecodedPlain"`
	CSharpTrailer      string `json:"csharpTrailer"`
	S2CDatagram        string `json:"s2cDatagram"`
}

func loadVectors(t *testing.T) matchVectors {
	t.Helper()
	p := filepath.Join("..", "..", "..", "..", "PBLabs", "src", "net", "test", "match-vectors.json")
	raw, err := os.ReadFile(p)
	if err != nil {
		t.Fatalf("read match-vectors.json: %v", err)
	}
	var v matchVectors
	if err := json.Unmarshal(raw, &v); err != nil {
		t.Fatalf("parse match-vectors.json: %v", err)
	}
	return v
}

func mustHex(t *testing.T, s string) []byte {
	t.Helper()
	b, err := hex.DecodeString(s)
	if err != nil {
		t.Fatalf("hex decode: %v", err)
	}
	return b
}

func TestEncodeActionsParity(t *testing.T) {
	v := loadVectors(t)
	hp := uint16(100)
	act := EncodeUserAction(3, ActionOut{
		PosRot: &PosRot{X: 12.5, Y: 1.75, Z: -30.25, Yaw: 1.2, Pitch: -0.3, Area: 0},
		HP:     &hp,
		Hits:   []HitInfo{{Start: [3]float32{1, 2, 3}, End: [3]float32{4, 5, 6}, VictimSlot: 2, Damage: 33, Part: 14, WeaponID: 100003001}},
	})
	if got := hex.EncodeToString(act); got != v.Actions {
		t.Fatalf("EncodeUserAction mismatch:\ngot:  %s\nwant: %s", got, v.Actions)
	}
}

func TestC2SDatagramParity(t *testing.T) {
	v := loadVectors(t)
	seed := 1.0
	rnd := func() float64 {
		seed = float64(uint32(seed*1103515245 + 12345))
		return seed / 4294967296.0
	}
	dg := BuildGameData(
		MatchHeader{Slot: 3, Time: 5.25, Respawn: 1, AccountID: 42},
		mustHex(t, v.Actions),
		RoomKey{UniqueRoomID: 0x00101005, RoomSeed: 0x02401004},
		rnd,
	)
	if got := hex.EncodeToString(dg); got != v.C2SDatagram {
		t.Fatalf("BuildGameData mismatch:\ngot:  %s\nwant: %s", got, v.C2SDatagram)
	}

	// Verify server-side decryption matches C# plain & trailer
	h, ok := ReadHeader(dg)
	if !ok || int(h.Length) != len(dg) {
		t.Fatalf("bad header: %+v", h)
	}
	regionLen := int(h.Length) - 25
	unrot := BitwiseDecrypt(dg[25:25+regionLen], (int(h.Length)%6)+1)
	blobLen := regionLen - 9
	plain, ok := Udp121DecryptC2S(unrot, blobLen, dg[2:6], dg[13:17])
	if !ok {
		t.Fatal("Udp121DecryptC2S failed")
	}
	if got := hex.EncodeToString(plain); got != v.CSharpDecodedPlain {
		t.Fatalf("C2S decrypt mismatch:\ngot:  %s\nwant: %s", got, v.CSharpDecodedPlain)
	}
	if got := hex.EncodeToString(unrot[blobLen:]); got != v.CSharpTrailer {
		t.Fatalf("C2S trailer mismatch:\ngot:  %s\nwant: %s", got, v.CSharpTrailer)
	}
}

func TestS2CDatagramParity(t *testing.T) {
	v := loadVectors(t)
	h, actions, ok := DecodeServerGameData(mustHex(t, v.S2CDatagram))
	if !ok {
		t.Fatal("DecodeServerGameData failed")
	}
	if h.Opcode != 4 || hex.EncodeToString(actions) != v.Actions {
		t.Fatalf("S2C decode mismatch: op=%d actions=%s", h.Opcode, hex.EncodeToString(actions))
	}
	acts := DecodeActions(actions)
	if len(acts) != 1 || acts[0].Slot != 3 || acts[0].HP == nil || *acts[0].HP != 100 {
		t.Fatalf("unexpected decoded actions: %+v", acts)
	}
	if acts[0].PosRot == nil || acts[0].PosRot.X != 12.5 || acts[0].PosRot.Y != 1.75 || acts[0].PosRot.Z != -30.25 {
		t.Fatalf("unexpected posRot: %+v", acts[0].PosRot)
	}
	if len(acts[0].Hits) != 1 || acts[0].Hits[0].VictimSlot != 2 || acts[0].Hits[0].Damage != 33 || acts[0].Hits[0].Part != 14 {
		t.Fatalf("unexpected hits: %+v", acts[0].Hits)
	}
}

func TestHandshakeAndHalf(t *testing.T) {
	h := BuildHandshake(OpRegister, 1, 7, RoomKey{UniqueRoomID: 0x00101005, RoomSeed: 0x02401004})
	if len(h) != 38 || (uint16(h[7])|uint16(h[8])<<8) != 38 {
		t.Fatalf("bad handshake len=%d", len(h))
	}
	wantTail := "8c2e2834" + "14303c2b" + "e4050700" + "05101000" + "04104002" + "ff"
	if got := hex.EncodeToString(h[17:]); got != wantTail {
		t.Fatalf("handshake tail mismatch:\ngot:  %s\nwant: %s", got, wantTail)
	}
	for _, x := range []float32{0, 1, -1, 0.5, 12.5, -30.25, 100, 1000.5} {
		got := FromHalf(ToHalf(x))
		if math.Abs(float64(got-x)) > math.Abs(float64(x))/1024.0 {
			t.Fatalf("half mismatch for %v: got %v", x, got)
		}
	}
}
