package web

import (
	"context"
	"crypto/rand"
	"crypto/subtle"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"log"
	"net"
	"net/http"
	"regexp"
	"strconv"
	"strings"
	"sync"
	"sync/atomic"
	"time"

	"github.com/gorilla/websocket"

	"pb-go/internal/config"
	"pb-go/internal/db"
	matchsrv "pb-go/internal/match/server"
)

var (
	devOriginRe = regexp.MustCompile(`^https?://[^/]+:800[01]$`)
	pidRe       = regexp.MustCompile(`^\d{1,20}$`)
)

type WSAcceptor func(ws *websocket.Conn, ip string)

type GMHooks struct {
	SyncAccount   func(playerID int64, rank, exp, accessLevel *int, nickname *string)
	GrantItem     func(playerID int64, itemID int, name string, equip int, count uint32) (handled bool, ok bool)
	RemoveItem    func(playerID int64, objectID int64)
	ReloadShop    func(ctx context.Context) (goods int, items int, notified int)
	Broadcast     func(msg string) int
	OnlinePlayers func() map[int64]bool
}

type Gateway struct {
	cfg           *config.Config
	db            *db.DB
	matchSrv      *matchsrv.Server
	acceptors     map[string]WSAcceptor
	kickGame      func(playerID int64) bool
	onWalletSync  func(playerID int64, gold, cash int, vipTier *int)
	onProfileSync func(playerID int64, gold, cash, ribbon, ensign, medal, master int, titleFlags *uint64, titleSlots *int)
	onItemGrant   func(playerID int64, itemID int, name string, durSec uint32) (handled bool, ok bool)
	onACReport    func(playerID int64, roomKey string, slot int, reason string)
	gmHooks       GMHooks
	gmSecret      []byte
	liveMatchesFn LiveMatchesFn
	simStatsFn    func() any
	logger        *log.Logger

	upgrader websocket.Upgrader
	liveTCP  atomic.Int64

	ipMu   sync.Mutex
	ipConn map[string]int
	rlMu   sync.Mutex
	rlHits map[string][]time.Time
}

func NewGateway(cfg *config.Config, database *db.DB, matchSrv *matchsrv.Server, logger *log.Logger) *Gateway {
	if logger == nil {
		logger = log.Default()
	}
	g := &Gateway{
		cfg:       cfg,
		db:        database,
		matchSrv:  matchSrv,
		acceptors: make(map[string]WSAcceptor),
		logger:    logger,
		ipConn:    make(map[string]int),
		rlHits:    make(map[string][]time.Time),
	}
	if strings.TrimSpace(cfg.TicketSecretRaw) != "" {
		g.gmSecret = []byte("gm-panel:" + cfg.TicketSecretRaw)
	} else {
		g.gmSecret = make([]byte, 32)
		_, _ = rand.Read(g.gmSecret)
	}
	g.upgrader = websocket.Upgrader{
		ReadBufferSize:    4096,
		WriteBufferSize:   4096,
		EnableCompression: false,
		CheckOrigin:       func(r *http.Request) bool { return g.isAllowedWSOrigin(r.Header.Get("Origin")) },
	}
	return g
}

func (g *Gateway) RegisterTarget(name string, fn WSAcceptor) {
	g.acceptors[name] = fn
}

func (g *Gateway) SetGameCallbacks(kickFn func(int64) bool, walletFn func(int64, int, int, *int)) {
	g.kickGame = kickFn
	g.onWalletSync = walletFn
}

func (g *Gateway) SetProfileSyncCallback(fn func(int64, int, int, int, int, int, int, *uint64, *int)) {
	g.onProfileSync = fn
}

func (g *Gateway) SetItemGrantCallback(fn func(int64, int, string, uint32) (bool, bool)) {
	g.onItemGrant = fn
}

func (g *Gateway) SetACReportCallback(fn func(int64, string, int, string)) {
	g.onACReport = fn
}

func (g *Gateway) SetSimStatsFn(fn func() any) {
	g.simStatsFn = fn
}

func (g *Gateway) SetGMHooks(h GMHooks) {
	g.gmHooks = h
}

func (g *Gateway) isAllowedAPIOrigin(origin string) bool {
	if devOriginRe.MatchString(origin) {
		return true
	}
	for _, o := range g.cfg.WebOrigins {
		if origin == o {
			return true
		}
	}
	return false
}

func (g *Gateway) isAllowedWSOrigin(origin string) bool {
	if origin == "" || len(g.cfg.WebOrigins) == 0 {
		return true
	}
	return g.isAllowedAPIOrigin(origin)
}

func (g *Gateway) clientIP(r *http.Request) string {
	if g.cfg.TrustProxy {
		if xff := r.Header.Get("X-Forwarded-For"); xff != "" {
			parts := strings.Split(xff, ",")
			for i := len(parts) - 1; i >= 0; i-- {
				ip := strings.TrimSpace(parts[i])
				if ip != "" {
					return ip
				}
			}
		}
	}
	host, _, err := net.SplitHostPort(r.RemoteAddr)
	if err != nil {
		return r.RemoteAddr
	}
	return strings.TrimPrefix(host, "::ffff:")
}

func (g *Gateway) isTrustedNode(r *http.Request) bool {
	if g.cfg.TicketSecretRaw != "" {
		return subtle.ConstantTimeCompare([]byte(r.Header.Get("X-PB-Node")), []byte(g.cfg.TicketSecretRaw)) == 1
	}
	ip := g.clientIP(r)
	return ip == "127.0.0.1" || ip == "::1"
}

func (g *Gateway) acquireIP(ip string) bool {
	if ip == "" || ip == "127.0.0.1" || ip == "::1" || g.cfg.WebMaxConnPerIP <= 0 {
		return true
	}
	g.ipMu.Lock()
	defer g.ipMu.Unlock()
	if g.ipConn[ip] >= g.cfg.WebMaxConnPerIP {
		return false
	}
	g.ipConn[ip]++
	return true
}

func (g *Gateway) releaseIP(ip string) {
	if ip == "" || ip == "127.0.0.1" || ip == "::1" || g.cfg.WebMaxConnPerIP <= 0 {
		return
	}
	g.ipMu.Lock()
	if g.ipConn[ip] > 1 {
		g.ipConn[ip]--
	} else {
		delete(g.ipConn, ip)
	}
	g.ipMu.Unlock()
}

func (g *Gateway) isRateLimited(key string) bool {
	now := time.Now()
	cutoff := now.Add(-time.Minute)
	g.rlMu.Lock()
	defer g.rlMu.Unlock()
	prev := g.rlHits[key]
	kept := prev[:0]
	for _, t := range prev {
		if t.After(cutoff) {
			kept = append(kept, t)
		}
	}
	if len(kept) >= 20 {
		g.rlHits[key] = kept
		return true
	}
	g.rlHits[key] = append(kept, now)
	return false
}

func readJSON(r *http.Request, dst any) error {
	raw, err := io.ReadAll(io.LimitReader(r.Body, 4096))
	if err != nil {
		return &db.APIError{Status: 400, Message: "invalid body"}
	}
	if len(raw) == 0 {
		raw = []byte("{}")
	}
	if err := json.Unmarshal(raw, dst); err != nil {
		return &db.APIError{Status: 400, Message: "invalid JSON body"}
	}
	return nil
}

func writeJSON(w http.ResponseWriter, status int, body any) {
	w.Header().Set("Content-Type", "application/json")
	w.WriteHeader(status)
	_ = json.NewEncoder(w).Encode(body)
}

func (g *Gateway) Handler() http.Handler {
	var matchHandler http.Handler
	if g.matchSrv != nil {
		matchHandler = g.matchSrv.Handler()
	}
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		p := r.URL.Path
		if (p == "/match" || p == "/voice") && matchHandler != nil {
			matchHandler.ServeHTTP(w, r)
			return
		}
		if p == "/tcp" {
			g.handleTCPUpgrade(w, r)
			return
		}
		if p == "/health" {
			targets := make([]string, 0, len(g.acceptors))
			for k := range g.acceptors {
				targets = append(targets, k)
			}
			w.Header().Set("Access-Control-Allow-Origin", "*")
			writeJSON(w, 200, map[string]any{
				"ok":             true,
				"mode":           "go-unified",
				"targets":        targets,
				"live":           map[string]int64{"tcp": g.liveTCP.Load()},
				"dedicatedMatch": g.matchSrv != nil,
			})
			return
		}
		if strings.HasPrefix(p, "/api/") {
			if origin := r.Header.Get("Origin"); origin != "" && g.isAllowedAPIOrigin(origin) {
				w.Header().Set("Access-Control-Allow-Origin", origin)
				w.Header().Set("Vary", "Origin")
			}
			w.Header().Set("Access-Control-Allow-Methods", "GET, POST, PUT, DELETE, OPTIONS")
			w.Header().Set("Access-Control-Allow-Headers", "Content-Type, Authorization, X-Device-Id")
			if r.Method == http.MethodOptions {
				w.WriteHeader(204)
				return
			}
			g.handleAPI(w, r, p)
			return
		}
		w.Header().Set("Content-Type", "text/plain")
		w.WriteHeader(404)
		_, _ = w.Write([]byte("go gateway: use ws /tcp?target=auth|game<N>, /match, GET /api/nodes or POST /api/register|login|kick\n"))
	})
}

func (g *Gateway) handleTCPUpgrade(w http.ResponseWriter, r *http.Request) {
	target := r.URL.Query().Get("target")
	if target == "auth-bot" {
		peer, _, _ := net.SplitHostPort(r.RemoteAddr)
		if !net.ParseIP(peer).IsLoopback() || r.Header.Get("X-Forwarded-For") != "" {
			http.NotFound(w, r)
			return
		}
	}
	acc := g.acceptors[target]
	if acc == nil {
		http.Error(w, "Not Found", http.StatusNotFound)
		return
	}
	ip := g.clientIP(r)
	if !g.acquireIP(ip) {
		http.Error(w, "Too Many Requests", http.StatusTooManyRequests)
		return
	}
	ws, err := g.upgrader.Upgrade(w, r, nil)
	if err != nil {
		g.releaseIP(ip)
		return
	}
	if tc, ok := ws.UnderlyingConn().(*net.TCPConn); ok {
		_ = tc.SetNoDelay(true)
	}
	ws.SetReadLimit(64 * 1024)
	g.liveTCP.Add(1)
	go func() {
		defer g.releaseIP(ip)
		defer g.liveTCP.Add(-1)
		acc(ws, ip)
	}()
}

func (g *Gateway) handleAPI(w http.ResponseWriter, r *http.Request, pathname string) {
	ip := g.clientIP(r)
	if ip == "" {
		ip = "unknown"
	}
	err := g.dispatchAPI(w, r, pathname, ip)
	if err == nil {
		return
	}
	var ae *db.APIError
	if errors.As(err, &ae) {
		writeJSON(w, ae.Status, map[string]string{"error": ae.Message})
		return
	}
	g.logger.Printf("[web-go] API error %s: %v", pathname, err)
	writeJSON(w, 500, map[string]string{"error": "internal error"})
}

func (g *Gateway) dispatchAPI(w http.ResponseWriter, r *http.Request, pathname, ip string) error {
	ctx := r.Context()
	switch {
	case r.Method == http.MethodGet && pathname == "/api/ping":
		w.Header().Set("Cache-Control", "no-store")
		writeJSON(w, 200, map[string]any{"ok": true, "t": time.Now().UnixMilli()})
		return nil

	case r.Method == http.MethodPost && pathname == "/api/register":
		if g.isRateLimited("register:" + ip) {
			return &db.APIError{Status: 429, Message: "too many requests, slow down"}
		}
		var body struct {
			Username string `json:"username"`
			Password string `json:"password"`
			Email    string `json:"email"`
			DeviceID string `json:"deviceId"`
		}
		if err := readJSON(r, &body); err != nil {
			return err
		}
		devID := db.SanitizeDeviceID(body.DeviceID)
		if devID == "" {
			devID = db.SanitizeDeviceID(r.Header.Get("X-Device-Id"))
		}
		if banned, reason, _ := g.db.IsDeviceBanned(ctx, devID, ip); banned {
			return &db.APIError{Status: 403, Message: "Perangkat ini telah di-ban dari server: " + reason}
		}
		if err := db.ValidateCredentials(body.Username, body.Password, body.Email); err != nil {
			return err
		}
		res, err := g.db.RegisterAccount(ctx, body.Username, body.Password, body.Email)
		if err != nil {
			return err
		}
		if pid := db.ParsePIDString(res.PlayerID); pid > 0 {
			_ = g.db.RecordPlayerDevice(ctx, pid, devID, ip, r.UserAgent())
		}
		writeJSON(w, 201, res)
		return nil

	case r.Method == http.MethodPost && pathname == "/api/login":
		if g.isRateLimited("login:" + ip) {
			return &db.APIError{Status: 429, Message: "too many requests, slow down"}
		}
		var body struct {
			Username string `json:"username"`
			Password string `json:"password"`
			DeviceID string `json:"deviceId"`
		}
		if err := readJSON(r, &body); err != nil {
			return err
		}
		devID := db.SanitizeDeviceID(body.DeviceID)
		if devID == "" {
			devID = db.SanitizeDeviceID(r.Header.Get("X-Device-Id"))
		}
		if banned, reason, _ := g.db.IsDeviceBanned(ctx, devID, ip); banned {
			return &db.APIError{Status: 403, Message: "Perangkat ini telah di-ban dari server: " + reason}
		}
		if err := db.ValidateCredentials(body.Username, body.Password, ""); err != nil {
			return err
		}
		res, err := g.db.LoginAccount(ctx, body.Username, body.Password)
		if err != nil {
			return err
		}
		if pid := db.ParsePIDString(res.PlayerID); pid > 0 {
			if ban, _ := g.db.ActiveBanForPlayer(ctx, pid); ban != nil && ban.Expire.After(time.Now()) {
				return &db.APIError{Status: 403, Message: "Akun ini sedang di-ban."}
			}
			_ = g.db.RecordPlayerDevice(ctx, pid, devID, ip, r.UserAgent())
		}
		writeJSON(w, 200, res)
		return nil

	case strings.HasPrefix(pathname, "/api/private/"):
		return g.handlePrivateAPI(w, r, pathname)

	case strings.HasPrefix(pathname, "/api/gm/"):
		return g.handleGMAPI(w, r, pathname)

	case r.Method == http.MethodGet && pathname == "/api/ranking":
		return g.handleRanking(w, r)

	case r.Method == http.MethodGet && pathname == "/api/live-matches":
		return g.handleLiveMatches(w, r)

	case r.Method == http.MethodGet && pathname == "/api/sim/stats":
		return g.handleSimStats(w, r)

	case pathname == "/api/reports":
		return g.handleReports(w, r)

	case r.Method == http.MethodGet && pathname == "/api/nodes":
		srvs, err := g.db.SystemServers(ctx)
		if err != nil {
			return err
		}
		chs, err := g.db.SystemChannels(ctx)
		if err != nil {
			return err
		}
		srvCnt, chCnt, err := g.db.OnlineCounts(ctx)
		if err != nil {
			return err
		}
		nodes := make([]map[string]any, 0, len(srvs))
		for _, s := range srvs {
			host := s.Host
			if g.cfg.AdvertiseHost != "" {
				host = g.cfg.AdvertiseHost
			}
			chList := make([]map[string]any, 0)
			for _, c := range chs {
				if c.ServerID == s.ID {
					chList = append(chList, map[string]any{
						"id": c.ID, "type": c.Type, "maxRooms": c.MaxRooms,
						"players": chCnt[fmt.Sprintf("%d:%d", c.ServerID, c.ID)],
					})
				}
			}
			nodes = append(nodes, map[string]any{
				"serverId": s.ID, "host": host, "port": s.Port, "type": s.Type, "state": s.State,
				"gateway": s.Gateway, "name": s.Name, "category": s.Category,
				"maxPlayers": s.MaxPlayers, "channelPlayers": s.ChannelPlayers,
				"players": srvCnt[s.ID], "channels": chList,
			})
		}
		var node any
		if g.cfg.NodeID != "" {
			node = g.cfg.NodeID
		}
		writeJSON(w, 200, map[string]any{"ok": true, "node": node, "nodes": nodes})
		return nil

	case r.Method == http.MethodPost && pathname == "/api/internal/ac-report":
		if !g.isTrustedNode(r) {
			writeJSON(w, 403, map[string]string{"error": "forbidden"})
			return nil
		}
		var body struct {
			PlayerID int64  `json:"playerId"`
			RoomKey  string `json:"roomKey"`
			Slot     int    `json:"slot"`
			Reason   string `json:"reason"`
		}
		if err := readJSON(r, &body); err != nil {
			return err
		}
		if g.onACReport != nil && body.PlayerID > 0 {
			g.onACReport(body.PlayerID, body.RoomKey, body.Slot, body.Reason)
		}
		writeJSON(w, 200, map[string]bool{"ok": true})
		return nil

	case r.Method == http.MethodPost && pathname == "/api/kick":
		if !g.isTrustedNode(r) {
			writeJSON(w, 403, map[string]string{"error": "forbidden"})
			return nil
		}
		var body struct {
			PID string `json:"pid"`
		}
		if err := readJSON(r, &body); err != nil {
			return err
		}
		if !pidRe.MatchString(body.PID) {
			return &db.APIError{Status: 400, Message: "pid required"}
		}
		pid, _ := strconv.ParseInt(body.PID, 10, 64)
		kicked := false
		if g.kickGame != nil {
			kicked = g.kickGame(pid)
		}
		writeJSON(w, 200, map[string]bool{"kicked": kicked})
		return nil

	default:
		writeJSON(w, 404, map[string]string{"error": "not found"})
		return nil
	}
}
