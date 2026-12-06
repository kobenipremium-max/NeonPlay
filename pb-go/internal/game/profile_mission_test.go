package game

import (
	"testing"
	"time"

	"pb-go/internal/config"
	"pb-go/internal/proto/pb"
	"pb-go/internal/shared"
)

func TestTitleChangeEquipRelease2376_2380(t *testing.T) {
	now := time.Now()
	p := shared.NewAccount(now)
	p.PlayerID = 101
	p.Rank = 5
	p.Ribbon = 3
	p.Title = shared.NewPlayerTitles()

	var sent [][]byte
	cl := &GameClient{
		Mgr:      &Manager{Cfg: &config.Config{}},
		Player:   p,
		sendHook: func(b []byte) { sent = append(sent, b) },
	}

	// 1. 2376: unlock Title 1 (requires 1 Ribbon, rank 1, bit 1 << 1)
	cl.handleTitleChange(pb.NewReader(pb.NewWriter(1).WriteC(1).Bytes()))

	if (p.Title.Flags & (uint64(1) << 1)) == 0 {
		t.Fatalf("expected title bit 1<<1 set, got flags=%#x", p.Title.Flags)
	}
	if (p.Title.Flags & 1) != 0 {
		t.Fatalf("unexpected bit 0 set (off-by-1 bug): flags=%#x", p.Title.Flags)
	}
	if p.Ribbon != 2 {
		t.Fatalf("expected 2 ribbons remaining, got %d", p.Ribbon)
	}

	var got2377, got2363, got2383 bool
	for _, pkt := range sent {
		op := int(pkt[0]) | (int(pkt[1]) << 8)
		r := pb.NewReader(pkt[2:])
		switch op {
		case 2377:
			got2377 = true
			errCode, _ := r.ReadD()
			slots, _ := r.ReadD()
			if errCode != 0 || slots != 1 {
				t.Fatalf("2377 mismatch: err=%d slots=%d", errCode, slots)
			}
		case 2363:
			got2363 = true
			_, _ = r.ReadQ()
			rib, _ := r.ReadD()
			if rib != 2 {
				t.Fatalf("2363 ribbon mismatch: got %d want 2", rib)
			}
		case 2383:
			got2383 = true
			_, _ = r.ReadD()
			flags, _ := r.ReadQ()
			if (uint64(flags) & (uint64(1) << 1)) == 0 {
				t.Fatalf("2383 flags mismatch: %#x", flags)
			}
		}
	}
	if !got2377 || !got2363 || !got2383 {
		t.Fatalf("missing title unlock packets: 2377=%v 2363=%v 2383=%v", got2377, got2363, got2383)
	}

	// 2. 2378: equip title 1 into slot 0
	sent = nil
	cl.handleTitleEquip(pb.NewReader(pb.NewWriter(2).WriteC(0).WriteC(1).Bytes()))
	if p.Title.Equiped1 != 1 {
		t.Fatalf("expected slot 0 equipped=1, got %d", p.Title.Equiped1)
	}
	if len(sent) != 1 || (int(sent[0][0])|(int(sent[0][1])<<8)) != 2379 {
		t.Fatalf("expected single 2379 ack")
	}
	r2379 := pb.NewReader(sent[0][2:])
	e79, _ := r2379.ReadD()
	s79, _ := r2379.ReadC()
	t79, _ := r2379.ReadC()
	if e79 != 0 || s79 != 0 || t79 != 1 {
		t.Fatalf("2379 mismatch: err=%d slot=%d title=%d", e79, s79, t79)
	}

	// 3. 2380: release slot 0
	sent = nil
	cl.handleTitleRelease(pb.NewReader(pb.NewWriter(2).WriteC(0).WriteC(1).Bytes()))
	if p.Title.Equiped1 != 0 {
		t.Fatalf("expected slot 0 released, got %d", p.Title.Equiped1)
	}
	if len(sent) != 1 || (int(sent[0][0])|(int(sent[0][1])<<8)) != 2381 {
		t.Fatalf("expected single 2381 ack")
	}
	if e81, _ := pb.NewReader(sent[0][2:]).ReadD(); e81 != 0 {
		t.Fatalf("2381 err=%d", e81)
	}
}

func TestMissionBuySelectDelete(t *testing.T) {
	now := time.Now()
	p := shared.NewAccount(now)
	p.PlayerID = 102
	p.Gold = 20000
	p.Cash = 5000
	p.Mission = shared.NewPlayerMissions()

	var sent [][]byte
	cl := &GameClient{
		Mgr:      &Manager{Cfg: &config.Config{}},
		Player:   p,
		sendHook: func(b []byte) { sent = append(sent, b) },
	}

	// 1. 2364: buy card set 5 (price 5000 Gold)
	cl.handleMissionBuy(pb.NewReader(pb.NewWriter(2).WriteC(5).WriteC(0).Bytes()))
	if p.Gold != 15000 {
		t.Fatalf("expected Gold 15000 after buying set 5, got %d", p.Gold)
	}
	if p.Mission.At(0).CardSetID != 5 {
		t.Fatalf("expected slot 0 set=5, got %d", p.Mission.At(0).CardSetID)
	}
	if len(sent) != 1 {
		t.Fatalf("expected 1 packet for 2364, got %d", len(sent))
	}
	pkt := sent[0]
	if op := int(pkt[0]) | (int(pkt[1]) << 8); op != 2365 {
		t.Fatalf("expected op 2365, got %d", op)
	}
	// 2 (op) + 4 (err) + 4 (gold) + 1 (active) + 89 (questing) + 4 (cash) = 104 bytes
	if len(pkt) != 104 {
		t.Fatalf("expected 2365 packet len 104, got %d", len(pkt))
	}
	r := pb.NewReader(pkt[2:])
	errCode, _ := r.ReadD()
	gold, _ := r.ReadD()
	_, _ = r.ReadC()
	_ = r.Skip(89)
	cash, _ := r.ReadD()
	if errCode != 0 || gold != 15000 || cash != 5000 {
		t.Fatalf("2365 mismatch: err=%d gold=%d cash=%d", errCode, gold, cash)
	}

	// 2. 2360: select card 2 -> NO ACK must be sent
	sent = nil
	cl.handleMissionSelect(pb.NewReader(pb.NewWriter(4).WriteC(0).WriteC(2).WriteH(0).Bytes()))
	if len(sent) != 0 {
		t.Fatalf("expected NO ack for 2360, got %d packets", len(sent))
	}
	if p.Mission.At(0).CurrentCard != 2 {
		t.Fatalf("expected card 2 selected, got %d", p.Mission.At(0).CurrentCard)
	}

	// 3. 2366: delete slot 0 -> 2367 (2 + 4 + 89 = 95 bytes)
	sent = nil
	cl.handleMissionDelete(pb.NewReader(pb.NewWriter(1).WriteC(0).Bytes()))
	if p.Mission.At(0).CardSetID != 0 {
		t.Fatalf("expected slot 0 cleared, got %d", p.Mission.At(0).CardSetID)
	}
	if len(sent) != 1 || len(sent[0]) != 95 || (int(sent[0][0])|(int(sent[0][1])<<8)) != 2367 {
		t.Fatalf("expected 95-byte 2367 packet, got len=%d", len(sent[0]))
	}
}
