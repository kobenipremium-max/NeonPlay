package pb

import (
	"bytes"
	"encoding/binary"
	"encoding/hex"
	"encoding/json"
	"os"
	"path/filepath"
	"testing"
)

type pbVectors struct {
	CMess []struct {
		Mode int    `json:"mode"`
		Key  string `json:"key"`
		PT   string `json:"pt"`
		CT   string `json:"ct"`
	} `json:"cmess"`
	Seeds []struct {
		Seed int   `json:"seed"`
		Next []int `json:"next"`
	} `json:"seeds"`
}

func loadPBVectors(t *testing.T) pbVectors {
	t.Helper()
	raw, err := os.ReadFile(filepath.Join("..", "..", "..", "..", "PBLabs", "src", "net", "test", "vectors.json"))
	if err != nil {
		t.Fatalf("read vectors.json: %v", err)
	}
	var v pbVectors
	if err := json.Unmarshal(raw, &v); err != nil {
		t.Fatalf("parse vectors.json: %v", err)
	}
	return v
}

func mustHex(t *testing.T, s string) []byte {
	t.Helper()
	b, err := hex.DecodeString(s)
	if err != nil {
		t.Fatalf("hex: %v", err)
	}
	return b
}

func TestCMessVectorsParity(t *testing.T) {
	v := loadPBVectors(t)
	for i, c := range v.CMess {
		key := mustHex(t, c.Key)
		pt := mustHex(t, c.PT)
		ct := mustHex(t, c.CT)
		rnd := CMessRandom{R0: ct[0], R1: ct[1], R2: ct[2]}
		gotCT := CMessEncrypt(key, pt, c.Mode, &rnd)
		if !bytes.Equal(gotCT, ct) {
			t.Fatalf("vector %d encrypt mismatch:\ngot:  %x\nwant: %x", i, gotCT, ct)
		}
		gotPT, ok := CMessDecrypt(key, ct, c.Mode)
		if !ok || !bytes.Equal(gotPT, pt) {
			t.Fatalf("vector %d decrypt mismatch: ok=%v got=%x want=%x", i, ok, gotPT, pt)
		}
		bad := append([]byte(nil), ct...)
		bad[4+len(pt)] ^= 0x55
		if _, ok := CMessDecrypt(key, bad, c.Mode); ok {
			t.Fatalf("vector %d bad pad accepted", i)
		}
	}
}

func TestSessionSeedsAndFrameDecoder(t *testing.T) {
	v := loadPBVectors(t)
	for _, s := range v.Seeds {
		cur := s.Seed
		for idx, want := range s.Next {
			cur = NextSessionSeed(cur)
			if cur != want {
				t.Fatalf("seed %d step %d: got %d want %d", s.Seed, idx, cur, want)
			}
		}
	}

	mk := func(payload []byte) []byte {
		out := make([]byte, 2+len(payload)+5)
		binary.LittleEndian.PutUint16(out[0:2], uint16(len(payload)+2))
		copy(out[2:], payload)
		return out
	}
	stream := append(mk([]byte{0x02, 0x09, 1, 2, 3}), mk([]byte{0x1d, 0x09})...)
	var dec FrameDecoder
	var all []Frame
	all = append(all, dec.Push(stream[:4])...)
	all = append(all, dec.Push(stream[4:13])...)
	all = append(all, dec.Push(stream[13:])...)
	if len(all) != 2 || !bytes.Equal(all[0].Payload[:5], []byte{0x02, 0x09, 1, 2, 3}) {
		t.Fatalf("FrameDecoder mismatch: %+v", all)
	}
	if binary.LittleEndian.Uint16(all[1].Payload[:2]) != 2333 {
		t.Fatalf("second frame opcode mismatch")
	}
}

func TestRSA1360AndConnectAck(t *testing.T) {
	mod, exp, err := GenerateSessionKeys(42)
	if err != nil {
		t.Fatalf("GenerateSessionKeys(1360-bit): %v", err)
	}
	if len(mod) < 160 || len(exp) == 0 {
		t.Fatalf("unexpected key sizes mod=%d exp=%d", len(mod), len(exp))
	}
	ack := WriteConnectAck(42, 1234, mod, exp)
	if binary.LittleEndian.Uint16(ack[0:2]) != 2306 {
		t.Fatalf("expected opcode 2306")
	}
}
