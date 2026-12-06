package game

import (
	"context"
	"encoding/binary"
	"testing"
)

func TestEncodeClanDetailTailLayoutAndLength(t *testing.T) {
	var hi [5]struct {
		nick      string
		nickColor int
		value     uint32
	}
	hi[0] = struct {
		nick      string
		nickColor int
		value     uint32
	}{nick: "YouKnowJAVANESE_", nickColor: 2, value: 2193092}
	hi[1].nick, hi[1].nickColor, hi[1].value = "PlayerTwo", 5, 1972
	hi[2].nick, hi[2].nickColor, hi[2].value = "Winner", 1, 109
	hi[3].nick, hi[3].nickColor, hi[3].value = "KDMaster", 3, 116
	hi[4].nick, hi[4].nickColor, hi[4].value = "MatchPro", 4, 234

	tail := encodeClanDetailTail(1000000, 11680000, hi)
	if len(tail) != 148 {
		t.Fatalf("expected 148 tail bytes, got %d", len(tail))
	}
	if tail[0] != 0x53 {
		t.Fatalf("expected magic 0x53, got %#x", tail[0])
	}
	if got := binary.LittleEndian.Uint32(tail[1:5]); got != 1000000 {
		t.Fatalf("prevExp=%d, want 1000000", got)
	}
	if got := binary.LittleEndian.Uint32(tail[5:9]); got != 11680000 {
		t.Fatalf("nextExp=%d, want 11680000", got)
	}
	if got := binary.LittleEndian.Uint32(tail[9+3*27+23 : 9+3*27+27]); got != 116 {
		t.Fatalf("highlight[3] kd=%d, want 116", got)
	}

	var mgr Manager
	pkt := mgr.clanDetailAck(context.Background(), 7, nil)
	if len(pkt) != 1613 {
		t.Fatalf("clanDetailAck len=%d, want 1613", len(pkt))
	}
}
