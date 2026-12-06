package game

import (
	"bytes"
	"encoding/json"
	"io"
	"net/http"
	"net/http/httptest"
	"testing"
	"time"

	"pb-go/internal/match/core"
	matchsrv "pb-go/internal/match/server"
)

func TestRemoteMatchClientSyncsAndEnforcesSecret(t *testing.T) {
	const secret = "test-secret-xyz"
	srv := matchsrv.New(matchsrv.Config{
		TicketSecretRaw: secret,
		Data:            &core.MatchData{},
	})
	ts := httptest.NewServer(srv.Handler())
	defer ts.Close()

	// Wrong secret must return 403
	req, _ := http.NewRequest(http.MethodPost, ts.URL+"/internal/round", bytes.NewReader([]byte(`{}`)))
	req.Header.Set("X-PB-Node", "wrong-secret")
	resp, err := http.DefaultClient.Do(req)
	if err != nil {
		t.Fatalf("http request failed: %v", err)
	}
	_ = resp.Body.Close()
	if resp.StatusCode != http.StatusForbidden {
		t.Fatalf("expected 403 for wrong secret, got %d", resp.StatusCode)
	}

	client := NewRemoteMatchClient(ts.URL, secret, nil)
	acc := 10
	ls := 0
	client.RespawnSyncDirect(core.RespawnSyncIn{
		UniqueRoomID: 0x1234,
		RoomSeed:     0x5678,
		StartTick:    time.Now().UnixMilli(),
		Type:         0,
		Round:        1,
		Slot:         0,
		RespawnCount: 1,
		AccountID:    &acc,
		LeaderSlot:   &ls,
		Weapons:      &core.WeaponsLoadout{Primary: 103001},
	})
	client.RoundSyncDirect(0x1234, 0x5678, 2, true)
	client.SetLeaderSlotDirect(0x1234, 0x5678, 1)
	client.DisconnectSlotDirect("1234-5678", 0)
	client.KickSlotDirect("1234-5678", 0)
	client.EndRoomDirect(0x1234, 0x5678)

	// Give async goroutines a short window to finish before closing test server
	time.Sleep(150 * time.Millisecond)

	hResp, err := http.Get(ts.URL + "/health")
	if err != nil {
		t.Fatalf("health check failed: %v", err)
	}
	defer hResp.Body.Close()
	body, _ := io.ReadAll(hResp.Body)
	var health struct {
		OK bool `json:"ok"`
	}
	if err := json.Unmarshal(body, &health); err != nil || !health.OK {
		t.Fatalf("unexpected health response: %s (%v)", string(body), err)
	}
}
