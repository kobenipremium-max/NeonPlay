package auth

import (
	"bytes"
	"encoding/binary"
	"testing"
)

func TestValidateKeyAndPackets(t *testing.T) {
	if got := ValidateKey(1234, 56, 78); got != 78235056 {
		t.Fatalf("ValidateKey got %d want 78235056", got)
	}
	pkt := PointCashAck(0, 80000, 100000, 5)
	if binary.LittleEndian.Uint16(pkt[0:2]) != 1061 || len(pkt) != 18 {
		t.Fatalf("unexpected PointCashAck: len=%d op=%d", len(pkt), binary.LittleEndian.Uint16(pkt[0:2]))
	}
	login := LoginAck(ErrSuccess, 123456, 0x87fd776e, 42, "vicky", true)
	if binary.LittleEndian.Uint16(login[0:2]) != 1283 {
		t.Fatalf("unexpected LoginAck opcode")
	}
	if !bytes.Contains(login, []byte("vicky")) {
		t.Fatalf("LoginAck missing username")
	}
	srvs := []ServerEntry{
		{ID: 0, State: true, Host: "127.0.0.1", Port: 39190, Type: 0, MaxPlayers: 1000},
		{ID: 1, State: true, Host: "10.0.0.10", Port: 39191, Type: 3, MaxPlayers: 1000, ChannelPlayers: 100},
	}
	var chs []ChannelEntry
	for i := 0; i < 11; i++ {
		chs = append(chs, ChannelEntry{ServerID: 1, ID: i, Type: 1})
	}
	gs, err := GameServerStateAck(srvs, chs)
	if err != nil || binary.LittleEndian.Uint16(gs[0:2]) != 2400 {
		t.Fatalf("GameServerStateAck failed: err=%v", err)
	}
}
