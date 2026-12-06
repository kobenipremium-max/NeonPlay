package web

import (
	"net/http"
	"net/http/httptest"
	"testing"

	"pb-go/internal/config"
)

func TestGMTokenSignAndVerify(t *testing.T) {
	gw := NewGateway(&config.Config{TicketSecretRaw: "test-secret-123"}, nil, nil, nil)
	tok, err := gw.issueGMToken(42)
	if err != nil {
		t.Fatalf("issueGMToken: %v", err)
	}
	pid, ok := gw.verifyGMToken(tok)
	if !ok || pid != 42 {
		t.Fatalf("expected pid=42 ok=true, got pid=%d ok=%v", pid, ok)
	}
	if _, ok := gw.verifyGMToken(tok + "tamper"); ok {
		t.Fatalf("expected tampered token to fail verification")
	}
}

func TestGMOverviewRequiresAuth(t *testing.T) {
	gw := NewGateway(&config.Config{TicketSecretRaw: "test-secret-123"}, nil, nil, nil)
	req := httptest.NewRequest(http.MethodGet, "/api/gm/overview", nil)
	res := httptest.NewRecorder()
	gw.Handler().ServeHTTP(res, req)
	if res.Code != http.StatusUnauthorized {
		t.Fatalf("expected 401 without bearer token, got %d (%s)", res.Code, res.Body.String())
	}
}

func TestGMRoleNames(t *testing.T) {
	if gmRoleName(0) != "Normal" {
		t.Fatalf("expected Normal, got %s", gmRoleName(0))
	}
	if gmRoleName(50) != "Moderator" {
		t.Fatalf("expected Moderator, got %s", gmRoleName(50))
	}
	if gmRoleName(100) != "Admin / GameMaster" {
		t.Fatalf("expected Admin / GameMaster, got %s", gmRoleName(100))
	}
}

func TestGMAnticheatAndDeviceBanRequireAuth(t *testing.T) {
	gw := NewGateway(&config.Config{TicketSecretRaw: "test-secret-123"}, nil, nil, nil)
	for _, tc := range []struct {
		method string
		path   string
	}{
		{http.MethodGet, "/api/gm/anticheat"},
		{http.MethodPost, "/api/gm/device-bans"},
		{http.MethodDelete, "/api/gm/device-bans/1"},
	} {
		req := httptest.NewRequest(tc.method, tc.path, nil)
		res := httptest.NewRecorder()
		gw.Handler().ServeHTTP(res, req)
		if res.Code != http.StatusUnauthorized {
			t.Fatalf("%s %s expected 401 without token, got %d", tc.method, tc.path, res.Code)
		}
	}
}

func TestNormalizeShopCSV(t *testing.T) {
	parts, norm, err := normalizeShopCSV("86400; 259200;604800")
	if err != nil || len(parts) != 3 || norm != "86400,259200,604800" {
		t.Fatalf("normalizeShopCSV semicolon mismatch: parts=%v norm=%q err=%v", parts, norm, err)
	}
	if _, _, err := normalizeShopCSV("100,-5"); err == nil {
		t.Fatalf("expected error for negative shop value")
	}
	if _, _, err := normalizeShopCSV(" "); err == nil {
		t.Fatalf("expected error for empty shop CSV")
	}
}

func TestGMShopNewRoutesRequireAuth(t *testing.T) {
	gw := NewGateway(&config.Config{TicketSecretRaw: "test-secret-123"}, nil, nil, nil)
	for _, tc := range []struct {
		method string
		path   string
	}{
		{http.MethodGet, "/api/gm/shop/catalog"},
		{http.MethodPost, "/api/gm/shop/bulk-visibility"},
		{http.MethodPatch, "/api/gm/shop/103001/visibility"},
	} {
		req := httptest.NewRequest(tc.method, tc.path, nil)
		res := httptest.NewRecorder()
		gw.Handler().ServeHTTP(res, req)
		if res.Code != http.StatusUnauthorized {
			t.Fatalf("%s %s expected 401 without token, got %d", tc.method, tc.path, res.Code)
		}
	}
}
