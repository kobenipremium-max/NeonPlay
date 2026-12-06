package web

import (
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"testing"

	"pb-go/internal/config"
)

func TestGatewayHealthPingAndCORS(t *testing.T) {
	cfg := &config.Config{
		WebOrigins:      []string{"https://example.com"},
		WebMaxConnPerIP: 32,
	}
	gw := NewGateway(cfg, nil, nil, nil)
	ts := httptest.NewServer(gw.Handler())
	defer ts.Close()

	resp, err := http.Get(ts.URL + "/health")
	if err != nil || resp.StatusCode != 200 {
		t.Fatalf("/health failed: resp=%v err=%v", resp, err)
	}
	var h map[string]any
	_ = json.NewDecoder(resp.Body).Decode(&h)
	_ = resp.Body.Close()
	if h["ok"] != true || h["mode"] != "go-unified" {
		t.Fatalf("unexpected health body: %+v", h)
	}

	req, _ := http.NewRequest(http.MethodGet, ts.URL+"/api/ping", nil)
	req.Header.Set("Origin", "https://example.com")
	resp2, err := http.DefaultClient.Do(req)
	if err != nil || resp2.StatusCode != 200 {
		t.Fatalf("/api/ping failed: %v", err)
	}
	if got := resp2.Header.Get("Access-Control-Allow-Origin"); got != "https://example.com" {
		t.Fatalf("CORS mismatch: %q", got)
	}
	_ = resp2.Body.Close()
}
