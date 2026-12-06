package main

import (
	"bytes"
	"context"
	"encoding/json"
	"log"
	"net/http"
	"os"
	"os/signal"
	"path/filepath"
	"strings"
	"syscall"
	"time"

	"pb-go/internal/match/core"
	"pb-go/internal/match/server"
)

func envStr(k, def string) string {
	if v := strings.TrimSpace(os.Getenv(k)); v != "" {
		return v
	}
	return def
}

func envBool(k string) bool {
	v := strings.ToLower(strings.TrimSpace(os.Getenv(k)))
	return v == "1" || v == "true" || v == "yes"
}

func main() {
	addr := envStr("PB_MATCH_ADDR", "127.0.0.1:8091")
	dataPath := envStr("PB_MATCH_DATA", filepath.Join("..", "PBLabs", "src", "host", "data", "matchData.json"))
	secret := os.Getenv("PB_TICKET_SECRET")
	if secret == "" {
		log.Println("[pb-match] WARNING: PB_TICKET_SECRET not set; using ephemeral secret (dev/test only)")
	}
	var origins []string
	if raw := strings.TrimSpace(os.Getenv("PB_WEB_ORIGINS")); raw != "" {
		for _, p := range strings.Split(raw, ",") {
			if p = strings.TrimSpace(p); p != "" {
				origins = append(origins, p)
			}
		}
	}

	data, err := core.LoadMatchData(dataPath)
	if err != nil {
		log.Fatalf("[pb-match] failed to load matchData (%s): %v", dataPath, err)
	}
	log.Printf("[pb-match] loaded matchData: %d maps, %d charaHp, %d itemStats", len(data.Maps), len(data.CharaHP), len(data.ItemStats))

	udpAddr := envStr("PB_MATCH_UDP_ADDR", ":8443")
	publicIP := strings.TrimSpace(os.Getenv("PB_MATCH_PUBLIC_IP"))
	var stunURLs []string
	if raw := strings.TrimSpace(os.Getenv("PB_STUN_URLS")); raw != "" {
		for _, p := range strings.Split(raw, ",") {
			if p = strings.TrimSpace(p); p != "" {
				stunURLs = append(stunURLs, p)
			}
		}
	}

	srv := server.New(server.Config{
		TicketSecretRaw: secret,
		WebOrigins:      origins,
		TrustProxy:      envBool("PB_TRUST_PROXY"),
		UDPAddr:         udpAddr,
		PublicIP:        publicIP,
		STUNURLs:        stunURLs,
		Data:            data,
	})
	defer func() { _ = srv.Close() }()
	if acURL := strings.TrimSpace(os.Getenv("PB_AC_WEBHOOK_URL")); acURL != "" {
		acClient := &http.Client{Timeout: 3 * time.Second}
		srv.SetACCallback(func(playerID int64, roomKey string, slot int, reason string) {
			payload, err := json.Marshal(map[string]any{
				"playerId": playerID,
				"roomKey":  roomKey,
				"slot":     slot,
				"reason":   reason,
			})
			if err != nil {
				return
			}
			req, err := http.NewRequest(http.MethodPost, acURL, bytes.NewReader(payload))
			if err != nil {
				return
			}
			req.Header.Set("Content-Type", "application/json")
			if secret != "" {
				req.Header.Set("X-PB-Node", secret)
			}
			resp, err := acClient.Do(req)
			if err != nil {
				log.Printf("[pb-match] AC webhook error: %v", err)
				return
			}
			_ = resp.Body.Close()
		})
		log.Printf("[pb-match] AC webhook enabled -> %s", acURL)
	}

	httpSrv := &http.Server{
		Addr:              addr,
		Handler:           srv.Handler(),
		ReadHeaderTimeout: 10 * time.Second,
	}

	go func() {
		log.Printf("[pb-match] listening on %s", addr)
		if err := httpSrv.ListenAndServe(); err != nil && err != http.ErrServerClosed {
			log.Fatalf("[pb-match] listen error: %v", err)
		}
	}()

	stop := make(chan os.Signal, 1)
	signal.Notify(stop, syscall.SIGINT, syscall.SIGTERM)
	<-stop

	ctx, cancel := context.WithTimeout(context.Background(), 5*time.Second)
	defer cancel()
	_ = httpSrv.Shutdown(ctx)
	log.Println("[pb-match] stopped")
}
