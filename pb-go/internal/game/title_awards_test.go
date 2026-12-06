package game

import (
	"context"
	"testing"
	"time"

	"pb-go/internal/config"
	"pb-go/internal/shared"
)

func TestMajorTitleAwardsGrantAllFiveBerets(t *testing.T) {
	mgr := &Manager{Cfg: &config.Config{}}
	acc := shared.NewAccount(time.Now())
	acc.PlayerID = 9001
	// Unlock all 44 titles (as unlock-all-titles / :title does)
	acc.Title.Flags = (uint64(1) << 45) - 2
	acc.Title.Slots = 3

	acc.Mu.Lock()
	granted := mgr.EnsureOwnedTitleAwardsLocked(context.Background(), acc, time.Now())
	acc.Mu.Unlock()

	expected := map[int]bool{
		2700014: false,
		2700015: false,
		2700016: false,
		2700017: false,
		2700018: false,
	}
	if len(granted) != len(expected) {
		t.Fatalf("expected %d Major title berets granted, got %d", len(expected), len(granted))
	}
	for _, it := range granted {
		if _, ok := expected[it.ID]; !ok {
			t.Fatalf("unexpected title award item %d", it.ID)
		}
		if it.Equip != shared.ItemEquipPermanent {
			t.Fatalf("expected permanent equip (3) for %d, got %d", it.ID, it.Equip)
		}
		expected[it.ID] = true
	}
	for id, seen := range expected {
		if !seen || acc.Inventory.GetItem(id) == nil {
			t.Fatalf("expected Major title beret %d in inventory", id)
		}
	}

	// Second call must be idempotent (0 new items)
	acc.Mu.Lock()
	again := mgr.EnsureOwnedTitleAwardsLocked(context.Background(), acc, time.Now())
	acc.Mu.Unlock()
	if len(again) != 0 {
		t.Fatalf("expected idempotent backfill (0 items), got %d", len(again))
	}
}
