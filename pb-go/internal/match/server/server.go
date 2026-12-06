package server

import (
	"crypto/subtle"
	"encoding/json"
	"fmt"
	"hash/fnv"
	"log"
	"net"
	"net/http"
	"regexp"
	"runtime"
	"runtime/metrics"
	"strconv"
	"strings"
	"sync"
	"sync/atomic"
	"time"

	"github.com/gorilla/websocket"
	"github.com/pion/webrtc/v4"

	"pb-go/internal/match/core"
	"pb-go/internal/proto/matchudp"
	"pb-go/internal/ticket"
)

var (
	roomKeyRe   = regexp.MustCompile(`^[0-9a-f]{1,8}-[0-9a-f]{1,8}$`)
	devOriginRe = regexp.MustCompile(`^https?://[^/]+:800[01]$`)
)

const (
	numRoomShards   = 32
	maxPayloadBytes = 64 * 1024
	authTimeout     = 5 * time.Second
	blockDuration   = 60 * time.Second
	relQueueCap     = 64
	unrelQueueCap   = 8
	writeWait       = 5 * time.Second
	pongWait        = 60 * time.Second
	pingPeriod      = 25 * time.Second
)

type Config struct {
	TicketSecretRaw string
	WebOrigins      []string
	TrustProxy      bool
	UDPAddr         string   // e.g. "0.0.0.0:8443" (empty or "off" disables WebRTC UDP DataChannels)
	PublicIP        string   // optional 1:1 NAT public IP advertised as host ICE candidate
	STUNURLs        []string // optional STUN URLs sent in "ready"
	MatchConfig     *core.MatchConfig
	Data            *core.MatchData
	Logger          *log.Logger
}

type outMsg struct {
	msgType  int
	data     []byte
	reliable bool
}

type roomShard struct {
	srv          *Server
	mu           sync.Mutex
	core         *core.Core
	slotPeers    map[string]*peerConn
	slotPlayerID map[string]int64
	roomLeader   map[string]int
	lastRespawn  map[string]core.RespawnSyncIn
	blocked      map[string]int64
	warnLast     map[string]int64
}

type peerConn struct {
	id      string
	roomKey string
	slot    int
	shard   *roomShard
	ws      *websocket.Conn
	relCh   chan outMsg
	unrelCh chan []byte
	pongCh  chan []byte
	done    chan struct{}
	doneOnce sync.Once
	srv     *Server
	closed  atomic.Bool

	rtcActive  atomic.Bool
	dcOpenMask atomic.Uint32
	dcRelPtr   atomic.Pointer[webrtc.DataChannel]
	dcUnrelPtr atomic.Pointer[webrtc.DataChannel]
	rtcMu      sync.Mutex
	pc         *webrtc.PeerConnection
	pendingICE []webrtc.ICECandidateInit
}

type healthMemSnapshot struct {
	atMs        int64
	allocMB     float64
	sysMB       float64
	numGC       uint64
}

type Server struct {
	cfg          Config
	ticketSecret []byte
	shards       [numRoomShards]*roomShard
	peers        sync.Map // peerID -> *peerConn
	peerCount    atomic.Int64

	acMu       sync.RWMutex
	acCallback func(playerID int64, roomKey string, slot int, reason string)

	healthMu  sync.Mutex
	healthMem healthMemSnapshot

	connSeq    atomic.Uint64
	upgrader   websocket.Upgrader
	rtc        *rtcEngine
	voiceMu    sync.RWMutex
	voiceRooms map[string]map[int]*voicePeer
	logger     *log.Logger
	logCh      chan string
}

func New(cfg Config) *Server {
	l := cfg.Logger
	if l == nil {
		l = log.Default()
	}
	sec := ticket.SecretFromEnv(cfg.TicketSecretRaw)
	if len(sec) == 0 {
		sec = ticket.RandomSecret()
	}
	s := &Server{
		cfg:          cfg,
		ticketSecret: sec,
		voiceRooms:   make(map[string]map[int]*voicePeer),
		logger:       l,
		logCh:        make(chan string, 256),
	}
	if cfg.UDPAddr != "" {
		rtc, err := newRTCEngine(cfg.UDPAddr, cfg.PublicIP)
		if err != nil {
			l.Printf("[pb-match] WebRTC UDP disabled (%v)", err)
		} else {
			s.rtc = rtc
			if addr := rtc.LocalAddr(); addr != nil {
				l.Printf("[pb-match] WebRTC UDP DataChannel listening on %s", addr.String())
			}
		}
	}
	for i := 0; i < numRoomShards; i++ {
		sh := &roomShard{
			srv:          s,
			slotPeers:    make(map[string]*peerConn),
			slotPlayerID: make(map[string]int64),
			roomLeader:   make(map[string]int),
			lastRespawn:  make(map[string]core.RespawnSyncIn),
			blocked:      make(map[string]int64),
			warnLast:     make(map[string]int64),
		}
		sh.core = core.New(sh, core.Options{
			Config: cfg.MatchConfig,
			Data:   cfg.Data,
			HostPeer: func(room *core.RoomModel, peerID string) bool {
				p := room.GetPlayer(room.LeaderSlot)
				return p != nil && p.Client == peerID
			},
		})
		s.shards[i] = sh
	}
	go func() {
		for line := range s.logCh {
			s.logger.Print(line)
		}
	}()
	s.upgrader = websocket.Upgrader{
		ReadBufferSize:    4096,
		WriteBufferSize:   4096,
		EnableCompression: false,
		CheckOrigin:       s.checkOrigin,
	}
	return s
}

func (s *Server) Close() error {
	if s.rtc != nil {
		return s.rtc.Close()
	}
	return nil
}

func (s *Server) UDPAddr() net.Addr {
	if s.rtc == nil {
		return nil
	}
	return s.rtc.LocalAddr()
}

func (s *Server) logLine(line string) {
	select {
	case s.logCh <- line:
	default:
	}
}

func (s *Server) shardForKey(key string) *roomShard {
	h := fnv.New32a()
	_, _ = h.Write([]byte(key))
	return s.shards[h.Sum32()%numRoomShards]
}

func (s *Server) shardForRoom(uid, seed uint32) (*roomShard, string) {
	key := RoomKeyString(uid, seed)
	return s.shardForKey(key), key
}

func (s *Server) Handler() http.Handler {
	mux := http.NewServeMux()
	mux.HandleFunc("/health", s.handleHealth)
	mux.HandleFunc("/match", s.handleMatchWS)
	mux.HandleFunc("/voice", s.handleVoiceWS)
	mux.HandleFunc("/internal/respawn", s.handleInternalRespawn)
	mux.HandleFunc("/internal/round", s.handleInternalRound)
	mux.HandleFunc("/internal/end", s.handleInternalEnd)
	mux.HandleFunc("/internal/disconnect", s.handleInternalDisconnect)
	mux.HandleFunc("/internal/kick", s.handleInternalKick)
	mux.HandleFunc("/internal/leader", s.handleInternalLeader)
	return mux
}

func (s *Server) checkOrigin(r *http.Request) bool {
	origin := r.Header.Get("Origin")
	if origin == "" {
		return true
	}
	if devOriginRe.MatchString(origin) {
		return true
	}
	for _, allowed := range s.cfg.WebOrigins {
		if origin == allowed {
			return true
		}
	}
	return len(s.cfg.WebOrigins) == 0
}

func (s *Server) clientIP(r *http.Request) string {
	if s.cfg.TrustProxy {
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
	return host
}

func (s *Server) isTrustedNode(r *http.Request) bool {
	if s.cfg.TicketSecretRaw != "" {
		got := r.Header.Get("X-PB-Node")
		return subtle.ConstantTimeCompare([]byte(got), []byte(s.cfg.TicketSecretRaw)) == 1
	}
	ip := s.clientIP(r)
	return ip == "127.0.0.1" || ip == "::1" || ip == "::ffff:127.0.0.1"
}

func (s *Server) readMemSnapshot() healthMemSnapshot {
	nowMs := time.Now().UnixMilli()
	s.healthMu.Lock()
	defer s.healthMu.Unlock()
	if nowMs-s.healthMem.atMs < 2000 && s.healthMem.atMs != 0 {
		return s.healthMem
	}
	samples := [3]metrics.Sample{
		{Name: "/memory/classes/heap/objects:bytes"},
		{Name: "/memory/classes/total:bytes"},
		{Name: "/gc/cycles/total:gc-cycles"},
	}
	metrics.Read(samples[:])
	snap := healthMemSnapshot{atMs: nowMs}
	if samples[0].Value.Kind() == metrics.KindUint64 {
		snap.allocMB = float64(samples[0].Value.Uint64()) / (1024 * 1024)
	}
	if samples[1].Value.Kind() == metrics.KindUint64 {
		snap.sysMB = float64(samples[1].Value.Uint64()) / (1024 * 1024)
	}
	if samples[2].Value.Kind() == metrics.KindUint64 {
		snap.numGC = samples[2].Value.Uint64()
	}
	s.healthMem = snap
	return snap
}

func (s *Server) handleHealth(w http.ResponseWriter, r *http.Request) {
	var rooms int
	var stats core.Stats
	for _, sh := range s.shards {
		sh.mu.Lock()
		rooms += len(sh.core.Rooms)
		stats.Rx += sh.core.Stats.Rx
		stats.Tx += sh.core.Stats.Tx
		stats.Relayed += sh.core.Stats.Relayed
		stats.Dropped += sh.core.Stats.Dropped
		stats.Rejected += sh.core.Stats.Rejected
		sh.mu.Unlock()
	}
	peers := s.peerCount.Load()
	mem := s.readMemSnapshot()

	w.Header().Set("Content-Type", "application/json")
	w.Header().Set("Access-Control-Allow-Origin", "*")
	_ = json.NewEncoder(w).Encode(map[string]any{
		"ok":         true,
		"mode":       "dedicated",
		"udpEnabled": s.rtc != nil,
		"rooms":      rooms,
		"peers":      peers,
		"stats":      stats,
		"memAllocMB": mem.allocMB,
		"sysMemMB":   mem.sysMB,
		"numGc":      mem.numGC,
		"goroutines": runtime.NumGoroutine(),
	})
}

func RoomKeyString(uid, seed uint32) string {
	return fmt.Sprintf("%x-%x", uid, seed)
}

func (sh *roomShard) isBlockedLocked(key string, slot int, nowMs int64) bool {
	k := fmt.Sprintf("%s/%d", key, slot)
	until, ok := sh.blocked[k]
	if !ok {
		return false
	}
	if until > nowMs {
		return true
	}
	delete(sh.blocked, k)
	return false
}

// core.Sink methods — called while sh.mu is held by the caller of Core methods.

func (sh *roomShard) Send(peerID string, data []byte, reliable bool) {
	v, ok := sh.srv.peers.Load(peerID)
	if !ok {
		return
	}
	p := v.(*peerConn)
	if p == nil || p.closed.Load() {
		return
	}
	p.enqueueBinary(data, reliable)
}

func (sh *roomShard) Game(m core.GameSyncOut) {
	if m.Type != "sabotage" {
		return
	}
	key := RoomKeyString(m.Room.UniqueRoomID, m.Room.RoomSeed)
	room := sh.core.GetRoom(m.Room.UniqueRoomID, m.Room.RoomSeed)
	if room == nil || room.LeaderSlot < 0 {
		return
	}
	p := sh.slotPeers[fmt.Sprintf("%s/%d", key, room.LeaderSlot)]
	if p == nil || p.closed.Load() {
		return
	}
	payload, err := json.Marshal(map[string]any{"t": "gameSync", "msg": m})
	if err != nil {
		return
	}
	p.enqueueControl(payload)
}

func (sh *roomShard) Log(line string) {
	sh.srv.logLine("[match-core] " + line)
}

func (sh *roomShard) Warn(line string) {
	now := time.Now().UnixMilli()
	if len(sh.warnLast) > 256 {
		clear(sh.warnLast)
	}
	if last, ok := sh.warnLast[line]; ok && now-last < 5000 {
		return
	}
	sh.warnLast[line] = now
	sh.srv.logLine("[match-ac] " + line)
}

func (s *Server) SetACCallback(fn func(playerID int64, roomKey string, slot int, reason string)) {
	s.acMu.Lock()
	s.acCallback = fn
	s.acMu.Unlock()
}

func (s *Server) getACCallback() func(playerID int64, roomKey string, slot int, reason string) {
	s.acMu.RLock()
	fn := s.acCallback
	s.acMu.RUnlock()
	return fn
}

func (sh *roomShard) Kick(peerID, reason string) {
	v, ok := sh.srv.peers.Load(peerID)
	if !ok {
		return
	}
	p := v.(*peerConn)
	if p == nil {
		return
	}
	sk := fmt.Sprintf("%s/%d", p.roomKey, p.slot)
	sh.blocked[sk] = time.Now().Add(blockDuration).UnixMilli()
	pid := sh.slotPlayerID[sk]
	cb := sh.srv.getACCallback()
	sh.srv.logLine(fmt.Sprintf("[match] kicking %s (pid=%d): %s", peerID, pid, reason))
	if cb != nil && pid > 0 && strings.Contains(reason, "anti-cheat") {
		go cb(pid, p.roomKey, p.slot, reason)
	}
	go p.closeWithCode(4003, "KICKED")
}

func (p *peerConn) enqueueControl(data []byte) {
	if p.closed.Load() {
		return
	}
	select {
	case p.relCh <- outMsg{msgType: websocket.TextMessage, data: data, reliable: true}:
	case <-p.done:
	default:
		go p.closeWithCode(websocket.CloseGoingAway, "slow consumer")
	}
}

func (p *peerConn) enqueueBinary(data []byte, reliable bool) {
	if p.closed.Load() {
		return
	}
	if p.sendRTC(data, reliable) {
		return
	}
	if reliable {
		select {
		case p.relCh <- outMsg{msgType: websocket.BinaryMessage, data: data, reliable: true}:
		case <-p.done:
		default:
			go p.closeWithCode(websocket.CloseGoingAway, "slow consumer")
		}
		return
	}
	select {
	case p.unrelCh <- data:
	case <-p.done:
	default:
		// Drop stale unreliable state frame instead of stalling or evicting reliable events.
	}
}

func (p *peerConn) shutdown() {
	p.closed.Store(true)
	p.doneOnce.Do(func() {
		close(p.done)
	})
}

func (p *peerConn) closeWithCode(code int, reason string) {
	if !p.closed.CompareAndSwap(false, true) {
		return
	}
	p.doneOnce.Do(func() {
		close(p.done)
	})
	_ = p.ws.WriteControl(websocket.CloseMessage, websocket.FormatCloseMessage(code, reason), time.Now().Add(time.Second))
	_ = p.ws.Close()
	p.closeRTC()
}

func (p *peerConn) writePump() {
	ticker := time.NewTicker(pingPeriod)
	defer ticker.Stop()
	writeMsg := func(mt int, data []byte) bool {
		_ = p.ws.SetWriteDeadline(time.Now().Add(writeWait))
		if err := p.ws.WriteMessage(mt, data); err != nil {
			p.closeWithCode(websocket.CloseGoingAway, "write error")
			return false
		}
		return true
	}
	for {
		// Prioritize latency-probe pongs and reliable match events ahead of unreliable position updates.
		select {
		case <-p.done:
			return
		case pong := <-p.pongCh:
			if !writeMsg(websocket.TextMessage, pong) {
				return
			}
			continue
		case msg := <-p.relCh:
			if !writeMsg(msg.msgType, msg.data) {
				return
			}
			continue
		default:
		}

		select {
		case <-p.done:
			return
		case pong := <-p.pongCh:
			if !writeMsg(websocket.TextMessage, pong) {
				return
			}
		case msg := <-p.relCh:
			if !writeMsg(msg.msgType, msg.data) {
				return
			}
		case data := <-p.unrelCh:
			if !writeMsg(websocket.BinaryMessage, data) {
				return
			}
		case <-ticker.C:
			if p.closed.Load() {
				return
			}
			_ = p.ws.SetWriteDeadline(time.Now().Add(writeWait))
			if err := p.ws.WriteMessage(websocket.PingMessage, nil); err != nil {
				p.closeWithCode(websocket.CloseGoingAway, "ping error")
				return
			}
		}
	}
}

func closeWS(ws *websocket.Conn, code int, reason string) {
	_ = ws.WriteControl(websocket.CloseMessage, websocket.FormatCloseMessage(code, reason), time.Now().Add(time.Second))
	_ = ws.Close()
}

func (s *Server) receiveDatagram(p *peerConn, data []byte) {
	p.shard.mu.Lock()
	p.shard.core.Receive(p.id, data)
	p.shard.mu.Unlock()
}

func (s *Server) handleMatchWS(w http.ResponseWriter, r *http.Request) {
	q := r.URL.Query()
	roomKey := q.Get("room")
	slotStr := q.Get("slot")
	slot, err := strconv.Atoi(slotStr)
	if !roomKeyRe.MatchString(roomKey) || err != nil || slot < 0 || slot > 17 {
		http.Error(w, "bad room or slot", http.StatusBadRequest)
		return
	}
	ws, err := s.upgrader.Upgrade(w, r, nil)
	if err != nil {
		return
	}
	if tc, ok := ws.UnderlyingConn().(*net.TCPConn); ok {
		_ = tc.SetNoDelay(true)
	}
	ws.SetReadLimit(maxPayloadBytes)
	_ = ws.SetReadDeadline(time.Now().Add(authTimeout))

	msgType, rawAuth, err := ws.ReadMessage()
	if err != nil || msgType != websocket.TextMessage {
		closeWS(ws, 4005, "NO_TICKET")
		return
	}
	var authMsg struct {
		T      string `json:"t"`
		Ticket string `json:"ticket"`
	}
	if err := json.Unmarshal(rawAuth, &authMsg); err != nil || authMsg.T != "auth" {
		closeWS(ws, 4005, "BAD_TICKET")
		return
	}
	st, err := ticket.ReadSignalTicket(s.ticketSecret, authMsg.Ticket, time.Now())
	if err != nil || st.Key != roomKey || st.Slot != slot {
		closeWS(ws, 4005, "BAD_TICKET")
		return
	}

	sh := s.shardForKey(roomKey)
	seq := s.connSeq.Add(1)
	peerID := fmt.Sprintf("%s#%d#%d", roomKey, slot, seq)
	p := &peerConn{
		id:      peerID,
		roomKey: roomKey,
		slot:    slot,
		shard:   sh,
		ws:      ws,
		relCh:   make(chan outMsg, relQueueCap),
		unrelCh: make(chan []byte, unrelQueueCap),
		pongCh:  make(chan []byte, 4),
		done:    make(chan struct{}),
		srv:     s,
	}

	var replaced *peerConn
	sh.mu.Lock()
	if sh.isBlockedLocked(roomKey, slot, time.Now().UnixMilli()) {
		sh.mu.Unlock()
		closeWS(ws, 4003, "KICKED")
		return
	}
	sk := fmt.Sprintf("%s/%d", roomKey, slot)
	if old := sh.slotPeers[sk]; old != nil {
		replaced = old
		s.peers.Delete(old.id)
		s.peerCount.Add(-1)
		sh.core.PeerClosed(old.id)
	}
	s.peers.Store(peerID, p)
	s.peerCount.Add(1)
	sh.slotPeers[sk] = p
	if last, ok := sh.lastRespawn[sk]; ok {
		sh.core.RespawnSync(last)
	}
	sh.mu.Unlock()

	if replaced != nil {
		go replaced.closeWithCode(4001, "replaced")
	}

	_ = ws.SetReadDeadline(time.Now().Add(pongWait))
	ws.SetPongHandler(func(string) error {
		_ = ws.SetReadDeadline(time.Now().Add(pongWait))
		return nil
	})

	go p.writePump()

	readyPayload := map[string]any{
		"t":    "ready",
		"mode": "dedicated",
		"slot": slot,
		"rtc":  s.rtc != nil,
	}
	if s.rtc != nil && len(s.cfg.STUNURLs) > 0 {
		readyPayload["iceServers"] = []map[string]any{{"urls": s.cfg.STUNURLs}}
	}
	readyBytes, _ := json.Marshal(readyPayload)
	p.enqueueControl(readyBytes)

	defer func() {
		p.shutdown()
		_ = ws.Close()
		p.closeRTC()

		sh.mu.Lock()
		if _, loaded := s.peers.LoadAndDelete(peerID); loaded {
			s.peerCount.Add(-1)
		}
		if sh.slotPeers[sk] == p {
			delete(sh.slotPeers, sk)
		}
		sh.core.PeerClosed(peerID)
		sh.mu.Unlock()
	}()

	for {
		mt, data, err := ws.ReadMessage()
		if err != nil {
			return
		}
		_ = ws.SetReadDeadline(time.Now().Add(pongWait))
		if mt == websocket.TextMessage {
			var tm struct {
				T         string          `json:"t"`
				T0        float64         `json:"t0"`
				SDP       string          `json:"sdp"`
				Candidate json.RawMessage `json:"candidate"`
			}
			if json.Unmarshal(data, &tm) == nil {
				switch tm.T {
				case "ping":
					pong := make([]byte, 0, 48)
					pong = append(pong, `{"t":"pong","t0":`...)
					pong = strconv.AppendFloat(pong, tm.T0, 'f', -1, 64)
					pong = append(pong, '}')
					select {
					case p.pongCh <- pong:
					default:
					}
				case "rtc_offer":
					if s.rtc != nil && tm.SDP != "" {
						sdp := tm.SDP
						go p.handleRTCOffer(sdp)
					}
				case "rtc_ice":
					if s.rtc != nil && len(tm.Candidate) > 0 {
						p.handleRTCIce(tm.Candidate)
					}
				}
			}
			continue
		}
		if mt != websocket.BinaryMessage || len(data) < 22 {
			continue
		}
		h, ok := matchudp.ReadHeader(data)
		if !ok || int(h.Slot) != slot {
			continue
		}
		s.receiveDatagram(p, data)
	}
}

func (s *Server) RespawnSyncDirect(in core.RespawnSyncIn) {
	sh, key := s.shardForRoom(in.UniqueRoomID, in.RoomSeed)
	sk := fmt.Sprintf("%s/%d", key, in.Slot)
	sh.mu.Lock()
	if in.LeaderSlot != nil {
		sh.roomLeader[key] = *in.LeaderSlot
	} else if ls, ok := sh.roomLeader[key]; ok {
		in.LeaderSlot = &ls
	}
	if in.PlayerID > 0 {
		sh.slotPlayerID[sk] = in.PlayerID
	}
	sh.lastRespawn[sk] = in
	sh.core.RespawnSync(in)
	sh.mu.Unlock()
}

func (s *Server) RoundSyncDirect(uniqueRoomID, roomSeed uint32, round int, teamSwap bool) {
	sh, _ := s.shardForRoom(uniqueRoomID, roomSeed)
	sh.mu.Lock()
	sh.core.RoundSync(uniqueRoomID, roomSeed, round, teamSwap)
	sh.mu.Unlock()
}

func (s *Server) EndRoomDirect(uniqueRoomID, roomSeed uint32) {
	sh, key := s.shardForRoom(uniqueRoomID, roomSeed)
	sh.mu.Lock()
	peerIDs := sh.core.EndRoom(uniqueRoomID, roomSeed)
	delete(sh.roomLeader, key)
	prefix := key + "/"
	for k := range sh.blocked {
		if strings.HasPrefix(k, prefix) {
			delete(sh.blocked, k)
		}
	}
	for k := range sh.slotPlayerID {
		if strings.HasPrefix(k, prefix) {
			delete(sh.slotPlayerID, k)
		}
	}
	for k := range sh.lastRespawn {
		if strings.HasPrefix(k, prefix) {
			delete(sh.lastRespawn, k)
		}
	}
	var toClose []*peerConn
	for _, pid := range peerIDs {
		if v, ok := s.peers.Load(pid); ok {
			if p := v.(*peerConn); p != nil {
				toClose = append(toClose, p)
			}
		}
	}
	sh.mu.Unlock()
	for _, p := range toClose {
		go p.closeWithCode(1001, "ENDBATTLE")
	}
}

// DisconnectSlotDirect closes any active match socket for slot without blocking reconnects.
func (s *Server) DisconnectSlotDirect(key string, slot int) {
	sh := s.shardForKey(key)
	sk := fmt.Sprintf("%s/%d", key, slot)
	sh.mu.Lock()
	p := sh.slotPeers[sk]
	sh.mu.Unlock()
	if p != nil {
		go p.closeWithCode(1001, "LEFT")
	}
}

func (s *Server) KickSlotDirect(key string, slot int) {
	sh := s.shardForKey(key)
	sk := fmt.Sprintf("%s/%d", key, slot)
	sh.mu.Lock()
	sh.blocked[sk] = time.Now().Add(blockDuration).UnixMilli()
	p := sh.slotPeers[sk]
	sh.mu.Unlock()
	if p != nil {
		go p.closeWithCode(4003, "KICKED")
	}
}

func (s *Server) SetLeaderSlotDirect(uniqueRoomID, roomSeed uint32, leaderSlot int) {
	sh, key := s.shardForRoom(uniqueRoomID, roomSeed)
	sh.mu.Lock()
	sh.roomLeader[key] = leaderSlot
	sh.core.SetLeaderSlot(uniqueRoomID, roomSeed, leaderSlot)
	sh.mu.Unlock()
}

func (s *Server) handleInternalRespawn(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost || !s.isTrustedNode(r) {
		http.Error(w, "forbidden", http.StatusForbidden)
		return
	}
	var in core.RespawnSyncIn
	if err := json.NewDecoder(http.MaxBytesReader(w, r.Body, 64*1024)).Decode(&in); err != nil {
		http.Error(w, "bad json", http.StatusBadRequest)
		return
	}
	s.RespawnSyncDirect(in)
	w.Header().Set("Content-Type", "application/json")
	_, _ = w.Write([]byte(`{"ok":true}`))
}

func (s *Server) handleInternalEnd(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost || !s.isTrustedNode(r) {
		http.Error(w, "forbidden", http.StatusForbidden)
		return
	}
	var in struct {
		UniqueRoomID uint32 `json:"uniqueRoomId"`
		RoomSeed     uint32 `json:"roomSeed"`
	}
	if err := json.NewDecoder(http.MaxBytesReader(w, r.Body, 4096)).Decode(&in); err != nil {
		http.Error(w, "bad json", http.StatusBadRequest)
		return
	}
	s.EndRoomDirect(in.UniqueRoomID, in.RoomSeed)
	w.Header().Set("Content-Type", "application/json")
	_, _ = w.Write([]byte(`{"ok":true}`))
}

func (s *Server) handleInternalKick(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost || !s.isTrustedNode(r) {
		http.Error(w, "forbidden", http.StatusForbidden)
		return
	}
	var in struct {
		Key  string `json:"key"`
		Slot int    `json:"slot"`
	}
	if err := json.NewDecoder(http.MaxBytesReader(w, r.Body, 4096)).Decode(&in); err != nil {
		http.Error(w, "bad json", http.StatusBadRequest)
		return
	}
	s.KickSlotDirect(in.Key, in.Slot)
	w.Header().Set("Content-Type", "application/json")
	_, _ = w.Write([]byte(`{"ok":true}`))
}

func (s *Server) handleInternalLeader(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost || !s.isTrustedNode(r) {
		http.Error(w, "forbidden", http.StatusForbidden)
		return
	}
	var in struct {
		UniqueRoomID uint32 `json:"uniqueRoomId"`
		RoomSeed     uint32 `json:"roomSeed"`
		LeaderSlot   int    `json:"leaderSlot"`
	}
	if err := json.NewDecoder(http.MaxBytesReader(w, r.Body, 4096)).Decode(&in); err != nil {
		http.Error(w, "bad json", http.StatusBadRequest)
		return
	}
	s.SetLeaderSlotDirect(in.UniqueRoomID, in.RoomSeed, in.LeaderSlot)
	w.Header().Set("Content-Type", "application/json")
	_, _ = w.Write([]byte(`{"ok":true}`))
}

func (s *Server) handleInternalRound(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost || !s.isTrustedNode(r) {
		http.Error(w, "forbidden", http.StatusForbidden)
		return
	}
	var in struct {
		UniqueRoomID uint32 `json:"uniqueRoomId"`
		RoomSeed     uint32 `json:"roomSeed"`
		Round        int    `json:"round"`
		TeamSwap     bool   `json:"teamSwap"`
	}
	if err := json.NewDecoder(http.MaxBytesReader(w, r.Body, 4096)).Decode(&in); err != nil {
		http.Error(w, "bad json", http.StatusBadRequest)
		return
	}
	s.RoundSyncDirect(in.UniqueRoomID, in.RoomSeed, in.Round, in.TeamSwap)
	w.Header().Set("Content-Type", "application/json")
	_, _ = w.Write([]byte(`{"ok":true}`))
}

func (s *Server) handleInternalDisconnect(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost || !s.isTrustedNode(r) {
		http.Error(w, "forbidden", http.StatusForbidden)
		return
	}
	var in struct {
		Key  string `json:"key"`
		Slot int    `json:"slot"`
	}
	if err := json.NewDecoder(http.MaxBytesReader(w, r.Body, 4096)).Decode(&in); err != nil {
		http.Error(w, "bad json", http.StatusBadRequest)
		return
	}
	s.DisconnectSlotDirect(in.Key, in.Slot)
	w.Header().Set("Content-Type", "application/json")
	_, _ = w.Write([]byte(`{"ok":true}`))
}
