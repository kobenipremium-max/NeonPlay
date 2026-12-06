package web

import (
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"testing"

	"github.com/gorilla/websocket"

	"pb-go/internal/config"
)

func TestHandleLiveMatchesAndReportValidation(t *testing.T) {
	gw := NewGateway(&config.Config{}, nil, nil, nil)
	gw.SetLiveMatchesFn(func() ([]LiveMatchDTO, int) {
		return []LiveMatchDTO{
			{
				ServerID:   1,
				ChannelID:  0,
				RoomID:     1,
				RoomKey:    "1048576",
				Name:       "Mabar",
				MapID:      5,
				Mode:       "Deathmatch",
				Players:    4,
				MaxPlayers: 16,
				RedScore:   10,
				BlueScore:  8,
				State:      "playing",
			},
		}, 12
	})

	req := httptest.NewRequest(http.MethodGet, "/api/live-matches", nil)
	rec := httptest.NewRecorder()
	gw.Handler().ServeHTTP(rec, req)
	if rec.Code != 200 {
		t.Fatalf("expected 200, got %d: %s", rec.Code, rec.Body.String())
	}
	var payload struct {
		OK            bool           `json:"ok"`
		OnlinePlayers int            `json:"onlinePlayers"`
		Matches       []LiveMatchDTO `json:"matches"`
	}
	if err := json.Unmarshal(rec.Body.Bytes(), &payload); err != nil {
		t.Fatalf("decode response: %v", err)
	}
	if !payload.OK || payload.OnlinePlayers != 12 || len(payload.Matches) != 1 || payload.Matches[0].Name != "Mabar" {
		t.Fatalf("unexpected payload: %+v", payload)
	}

	if _, _, _, _, err := validateReportInput("invalid", "", "", "abcde"); err == nil {
		t.Fatalf("expected error on invalid category")
	}
	if _, _, _, _, err := validateReportInput("bug", "", "", "hey"); err == nil {
		t.Fatalf("expected error on short description")
	}
	cat, target, mName, desc, err := validateReportInput("CHEAT", " hacker ", "M. Station", " Wallhack di mid ")
	if err != nil {
		t.Fatalf("unexpected validation err: %v", err)
	}
	if cat != "cheat" || target != "hacker" || mName != "M. Station" || desc != "Wallhack di mid" {
		t.Fatalf("unexpected normalized values: %q %q %q %q", cat, target, mName, desc)
	}
}

func TestBotAuthGatewayRequiresDirectLoopback(t *testing.T) {
	gw := NewGateway(&config.Config{TrustProxy: true}, nil, nil, nil)
	gw.RegisterTarget("auth-bot", func(*websocket.Conn, string) { t.Error("no WebSocket upgrade expected") })
	for _, tc := range []struct {
		name, peer, forwarded string
		want                  int
	}{
		{"public", "192.0.2.4:5000", "", http.StatusNotFound},
		{"spoofed local address", "192.0.2.4:5000", "127.0.0.1", http.StatusNotFound},
		{"proxied", "127.0.0.1:5000", "192.0.2.4", http.StatusNotFound},
		{"direct runner", "127.0.0.1:5000", "", http.StatusBadRequest},
	} {
		t.Run(tc.name, func(t *testing.T) {
			req := httptest.NewRequest(http.MethodGet, "/tcp?target=auth-bot", nil)
			req.RemoteAddr = tc.peer
			if tc.forwarded != "" {
				req.Header.Set("X-Forwarded-For", tc.forwarded)
			}
			res := httptest.NewRecorder()
			gw.handleTCPUpgrade(res, req)
			if res.Code != tc.want {
				t.Fatalf("status=%d, want %d", res.Code, tc.want)
			}
		})
	}
}
