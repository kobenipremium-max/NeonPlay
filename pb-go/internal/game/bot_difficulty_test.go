package game

import (
	"context"
	"testing"

	"pb-go/internal/config"
)

func TestBotDifficultyDefaultsLevel8To9(t *testing.T) {
	ch := &ChannelModel{ServerID: 1, ID: 0, Type: 1, MaxRooms: 20}
	rm := NewRoomModel(1, ch, nil, nil)
	if rm.AILevel != 8 {
		t.Fatalf("expected NewRoomModel default AILevel=8, got %d", rm.AILevel)
	}

	if got := simBotSkillForLevel(8); got != 0.8 {
		t.Fatalf("expected simBotSkillForLevel(8)=0.8, got %v", got)
	}
	if got := simBotSkillForLevel(9); got != 0.9 {
		t.Fatalf("expected simBotSkillForLevel(9)=0.9, got %v", got)
	}
	if got := simBotSkillForLevel(0); got != 0.85 {
		t.Fatalf("expected simBotSkillForLevel(0)=0.85, got %v", got)
	}

	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()

	mgr := NewManager(ctx, &config.Config{}, nil, nil, nil, nil, nil, nil, nil)
	for i := 0; i < 3; i++ {
		mgr.channels[1] = append(mgr.channels[1], &ChannelModel{ServerID: 1, ID: i, Type: 1, MaxRooms: 20})
	}
	sim := mgr.StartBotSim(ctx, 240)
	if sim == nil {
		t.Fatal("expected BotSim non-nil")
	}

	checked := 0
	for _, channel := range mgr.channels[1] {
		for _, r := range channel.RoomsSnapshot() {
			if r.AILevel < 8 || r.AILevel > 9 {
				t.Fatalf("expected BotSim room %d AILevel in [8,9], got %d", r.RoomID, r.AILevel)
			}
			checked++
		}
	}
	if checked == 0 {
		t.Fatal("expected BotSim to create at least one room")
	}
}
