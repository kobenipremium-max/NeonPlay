package auth

import (
	"bytes"
	"context"
	"encoding/base64"
	"encoding/binary"
	"encoding/json"
	"fmt"
	"log"
	"net"
	"net/http"
	"strconv"
	"strings"
	"sync"
	"time"

	"github.com/gorilla/websocket"

	"pb-go/internal/config"
	"pb-go/internal/db"
	"pb-go/internal/proto/pb"
	"pb-go/internal/ticket"
)

const (
	statusAuth uint32 = 0xff00ffff
	statusNone uint32 = 0xffffffff
)

type MetaHooks interface {
	OnGetUserInfo(ctx context.Context, sess *pb.Session, playerID int64)
	OnGetInvenInfo(ctx context.Context, sess *pb.Session, playerID int64)
	OnGetOption(ctx context.Context, sess *pb.Session, playerID int64)
	OnClanMemberInfo(ctx context.Context, sess *pb.Session, playerID int64, clanID int)
}

type MetaCloseHook interface {
	OnSessionClose(sessionID uint32)
}

type authState struct {
	sess            *pb.Session
	player          *db.AccountRow
	lastChannelList time.Time
	botLogin        bool
}

type Server struct {
	cfg          *config.Config
	db           *db.DB
	ticketSecret []byte
	kickLocal    func(playerID int64) bool
	hostsGame    func(serverID int) bool
	isBotAccount func(username string) bool
	meta         MetaHooks
	logger       *log.Logger

	mu            sync.Mutex
	sessions      map[uint32]*authState
	lastConnByIP  map[string]time.Time
	lastLoginByIP map[string]time.Time
	servers       []ServerEntry
	channels      []ChannelEntry
	lastReload    time.Time
	lastRefresh   time.Time
}

func NewServer(cfg *config.Config, database *db.DB, secret []byte, logger *log.Logger) *Server {
	if logger == nil {
		logger = log.Default()
	}
	return &Server{
		cfg:           cfg,
		db:            database,
		ticketSecret:  secret,
		logger:        logger,
		sessions:      make(map[uint32]*authState),
		lastConnByIP:  make(map[string]time.Time),
		lastLoginByIP: make(map[string]time.Time),
	}
}

func (s *Server) SetGameHooks(kickLocal func(int64) bool, hostsGame func(int) bool, meta MetaHooks) {
	s.kickLocal = kickLocal
	s.hostsGame = hostsGame
	s.meta = meta
}

func (s *Server) Start(ctx context.Context) error {
	if err := s.LoadServerData(ctx); err != nil {
		return err
	}
	res, err := s.db.Pool.Exec(ctx, `UPDATE accounts SET online = false WHERE online = true`)
	if err == nil && res.RowsAffected() > 0 {
		s.logger.Printf("[auth-go] reset %d stale online=true account(s)", res.RowsAffected())
	}
	if s.cfg.NoTCP {
		s.logger.Printf("[auth-go] WS /tcp only (PB_NO_TCP, %d servers, %d channels, features 0x%x)", len(s.servers), len(s.channels), s.features())
		return nil
	}
	addr := fmt.Sprintf("%s:%d", s.cfg.AuthHost, s.cfg.AuthPort)
	ln, err := net.Listen("tcp", addr)
	if err != nil {
		return err
	}
	s.logger.Printf("[auth-go] TCP listening on %s (%d servers, %d channels)", addr, len(s.servers), len(s.channels))
	go func() {
		<-ctx.Done()
		_ = ln.Close()
	}()
	go func() {
		for {
			conn, err := ln.Accept()
			if err != nil {
				return
			}
			go s.AcceptTCP(conn)
		}
	}()
	return nil
}

func (s *Server) LoadServerData(ctx context.Context) error {
	srvs, err := s.db.SystemServers(ctx)
	if err != nil {
		return err
	}
	chs, err := s.db.SystemChannels(ctx)
	if err != nil {
		return err
	}
	entries := make([]ServerEntry, 0, len(srvs))
	for _, r := range srvs {
		host := s.cfg.AdvertiseHost
		if host == "" {
			host = r.Host
		}
		typ, err := ParseEnum(SChannelType, r.Type)
		if err != nil {
			return err
		}
		entries = append(entries, ServerEntry{
			ID: r.ID, State: r.State, Host: host, Port: r.Port, Type: typ,
			MaxPlayers: r.MaxPlayers, ChannelPlayers: r.ChannelPlayers, Gateway: r.Gateway,
		})
	}
	chEntries := make([]ChannelEntry, 0, len(chs))
	for _, c := range chs {
		typ, err := ParseEnum(ChannelType, c.Type)
		if err != nil {
			return err
		}
		chEntries = append(chEntries, ChannelEntry{ServerID: c.ServerID, ID: c.ID, Type: typ})
	}
	s.mu.Lock()
	s.servers = entries
	s.channels = chEntries
	s.mu.Unlock()
	return nil
}

func (s *Server) reloadServerDataThrottled(ctx context.Context) {
	s.mu.Lock()
	due := time.Since(s.lastReload) >= time.Second
	if due {
		s.lastReload = time.Now()
	}
	s.mu.Unlock()
	if due {
		if err := s.LoadServerData(ctx); err != nil {
			s.logger.Printf("[auth-go] server list reload failed: %v", err)
		}
	}
}

func (s *Server) features() uint32 {
	f := uint32(0x87fd776e)
	sv := s.cfg.Server
	if !sv.EnableClan {
		f -= 0x1000
	}
	if !sv.EnableTicket {
		f -= 0x4000
	}
	if !sv.EnableTags {
		f -= 0x4000000
	}
	if !sv.EnablePlaytime || !s.runningPlaytimeEvent() {
		f -= 0x100
	}
	return f
}

func (s *Server) runningPlaytimeEvent() bool {
	nowStr := time.Now().UTC().Format("0601021504")
	nowNum, _ := strconv.Atoi(nowStr)
	for _, e := range s.cfg.PlaytimeEvents {
		if e.Begin <= nowNum && nowNum <= e.Ended {
			return true
		}
	}
	return false
}

func (s *Server) allocSession(ip string) (uint32, *authState, bool) {
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.cfg.ThrottleSeconds > 0 && ip != "::1" && !strings.HasPrefix(ip, "127.") {
		if prev, ok := s.lastConnByIP[ip]; ok && time.Since(prev).Seconds() < float64(s.cfg.ThrottleSeconds) {
			return 0, nil, false
		}
		s.lastConnByIP[ip] = time.Now()
	}
	var id uint32 = 1
	for id < 100000 {
		if _, used := s.sessions[id]; !used {
			break
		}
		id++
	}
	if id >= 100000 {
		return 0, nil, false
	}
	st := &authState{}
	s.sessions[id] = st
	return id, st, true
}

func (s *Server) sessionConfig(id uint32, ip string) pb.SessionConfig {
	return pb.SessionConfig{
		SessionID:      id,
		RemoteIP:       ip,
		FirstPacketIDs: []uint16{1281, 2309},
		PktBurst:       s.cfg.PktBurst,
		PktPerSec:      s.cfg.PktPerSec,
		IdleKickMin:    s.cfg.IdleKickMin,
		Logger:         func(m string) { s.logger.Printf("[auth-go] %s", m) },
	}
}

func (s *Server) SetBotAccounts(allow func(string) bool) { s.isBotAccount = allow }

func (s *Server) AcceptWebSocket(ws *websocket.Conn, ip string) {
	s.acceptWebSocket(ws, ip, false)
}

func (s *Server) AcceptBotWebSocket(ws *websocket.Conn, ip string) {
	s.acceptWebSocket(ws, ip, true)
}

func (s *Server) acceptWebSocket(ws *websocket.Conn, ip string, botLogin bool) {
	id, st, ok := s.allocSession(ip)
	if !ok {
		_ = ws.Close()
		return
	}
	st.botLogin = botLogin
	pb.ServeWebSocket(ws, s.sessionConfig(id, ip), &authHandler{srv: s, st: st})
}

func (s *Server) AcceptTCP(conn net.Conn) {
	ip, _, _ := net.SplitHostPort(conn.RemoteAddr().String())
	ip = strings.TrimPrefix(ip, "::ffff:")
	id, st, ok := s.allocSession(ip)
	if !ok {
		time.AfterFunc(500*time.Millisecond, func() { _ = conn.Close() })
		return
	}
	pb.ServeTCP(conn, s.sessionConfig(id, ip), &authHandler{srv: s, st: st})
}

type authHandler struct {
	srv *Server
	st  *authState
}

func (h *authHandler) KeepIdle(*pb.Session) bool        { return false }
func (h *authHandler) OnText(*pb.Session, []byte)       {}
func (h *authHandler) OnClose(sess *pb.Session, d bool) { h.srv.onClose(sess, h.st, d) }
func (h *authHandler) OnPacket(sess *pb.Session, op uint16, r *pb.Reader, raw []byte) {
	h.st.sess = sess
	h.srv.onPacket(context.Background(), sess, h.st, op, r, raw)
}

func (s *Server) onClose(sess *pb.Session, st *authState, destroy bool) {
	s.mu.Lock()
	delete(s.sessions, sess.SessionID)
	p := st.player
	st.player = nil
	s.mu.Unlock()
	if ch, ok := s.meta.(MetaCloseHook); ok {
		ch.OnSessionClose(sess.SessionID)
	}
	if destroy && p != nil {
		ctx, cancel := context.WithTimeout(context.Background(), 3*time.Second)
		defer cancel()
		if p.Online {
			_ = s.db.UpdateAccountCol(ctx, p.PlayerID, "online", false)
			s.logger.Printf("[auth-go] Account User: %s, Player UID: %d, Disconnected", p.Username, p.PlayerID)
		}
		if p.Status != statusNone {
			_ = s.db.UpdateAccountCol(ctx, p.PlayerID, "status", int64(statusNone))
		}
	}
}

type loginReq struct {
	hwSpec0       uint32
	mac           []byte
	resolution    string
	userFileList  string
	locale        uint8
	clientVersion string
	token         string
}

func readLoginReq(r *pb.Reader, raw []byte) (loginReq, error) {
	var out loginReq
	if len(raw) >= 9 {
		out.hwSpec0 = binary.LittleEndian.Uint32(raw[5:9])
	}
	if err := r.Skip(4); err != nil {
		return out, err
	}
	mac, err := r.ReadB(6)
	if err != nil {
		return out, err
	}
	out.mac = mac
	if err := r.Skip(21); err != nil {
		return out, err
	}
	w, err := r.ReadH()
	if err != nil {
		return out, err
	}
	h, err := r.ReadH()
	if err != nil {
		return out, err
	}
	out.resolution = fmt.Sprintf("%dx%d", w, h)
	if err := r.Skip(10); err != nil {
		return out, err
	}
	uflLen, err := r.ReadC()
	if err != nil {
		return out, err
	}
	ufl, err := r.ReadS(int(uflLen))
	if err != nil {
		return out, err
	}
	out.userFileList = ufl
	if err := r.Skip(16); err != nil {
		return out, err
	}
	loc, err := r.ReadC()
	if err != nil {
		return out, err
	}
	out.locale = loc
	v1, err := r.ReadC()
	if err != nil {
		return out, err
	}
	v2, err := r.ReadC()
	if err != nil {
		return out, err
	}
	out.clientVersion = fmt.Sprintf("%d.%d", v1, v2)
	if err := r.Skip(1); err != nil {
		return out, err
	}
	tLen, err := r.ReadH()
	if err != nil {
		return out, err
	}
	tb, err := r.ReadB(int(tLen))
	if err != nil {
		return out, err
	}
	out.token = base64.StdEncoding.EncodeToString(tb)
	return out, nil
}

func macString(mac []byte, sep string, upper bool) string {
	parts := make([]string, len(mac))
	for i, b := range mac {
		if upper {
			parts[i] = fmt.Sprintf("%02X", b)
		} else {
			parts[i] = fmt.Sprintf("%02x", b)
		}
	}
	return strings.Join(parts, sep)
}

func authLevel(a *db.AccountRow) int {
	if a.Access == -1 {
		return -1
	}
	if a.Access >= 100 {
		return 100
	}
	if a.Access >= 50 {
		return 50
	}
	if a.Rank == 58 {
		return 100
	}
	if a.Rank == 59 {
		return 50
	}
	return 0
}

func (s *Server) kickGameAnywhere(ctx context.Context, pid int64, srvID int) bool {
	if s.kickLocal != nil && s.kickLocal(pid) {
		return true
	}
	if s.hostsGame != nil && s.hostsGame(srvID) {
		return false
	}
	s.mu.Lock()
	gw := ""
	for _, sv := range s.servers {
		if sv.ID == srvID {
			gw = sv.Gateway
			break
		}
	}
	s.mu.Unlock()
	if gw == "" {
		return false
	}
	body, _ := json.Marshal(map[string]string{"pid": strconv.FormatInt(pid, 10)})
	req, err := http.NewRequestWithContext(ctx, http.MethodPost, strings.TrimRight(gw, "/")+"/api/kick", bytes.NewReader(body))
	if err != nil {
		return false
	}
	req.Header.Set("Content-Type", "application/json")
	if s.cfg.TicketSecretRaw != "" {
		req.Header.Set("X-PB-Node", s.cfg.TicketSecretRaw)
	}
	resp, err := http.DefaultClient.Do(req)
	if err != nil {
		return false
	}
	defer resp.Body.Close()
	var out struct {
		Kicked bool `json:"kicked"`
	}
	_ = json.NewDecoder(resp.Body).Decode(&out)
	return out.Kicked
}

func (s *Server) handleLogin(ctx context.Context, sess *pb.Session, st *authState, req loginReq) {
	if !st.botLogin {
		s.mu.Lock()
		prev, hasPrev := s.lastLoginByIP[sess.IP]
		s.lastLoginByIP[sess.IP] = time.Now()
		s.mu.Unlock()
		if hasPrev && time.Since(prev) < time.Second {
			sess.Close(false)
			return
		}
	}
	player, err := s.db.AccountByToken(ctx, req.token)
	if err != nil || player == nil ||
		(st.botLogin && (s.isBotAccount == nil || !s.isBotAccount(player.Username))) {
		sess.Send(LoginAck(ErrLoginIDPassIncorrect, 0, s.features(), 0, "", false))
		sess.Close(false)
		return
	}
	st.player = player
	st.lastChannelList = time.Now()

	sv := s.cfg.Server
	macNonZero := false
	for _, b := range req.mac {
		if b != 0 {
			macNonZero = true
			break
		}
	}
	minUser := s.cfg.MinUserSize
	if minUser > 3 {
		minUser = 3
	}
	valid := len(player.Username) >= minUser && len(player.Username) <= s.cfg.MaxUserSize &&
		(s.cfg.TestMode || len(player.Password) >= s.cfg.MinPassSize) &&
		macNonZero &&
		req.clientVersion == sv.ClientVersion &&
		(!sv.AccessUFL || req.userFileList == sv.UserFileList) &&
		req.resolution != "0x0"
	if !valid {
		sess.Send(DisconnectionSuccessAck(ErrDisconnectInvalidAuth))
		s.logger.Printf("[auth-go] login validation failed [%s] ver=%s res=%s", player.Username, req.clientVersion, req.resolution)
		sess.Close(true)
		return
	}
	deny := func(code uint32, why string) {
		sess.Send(LoginAck(code, 0, s.features(), player.PlayerID, player.Username, true))
		s.logger.Printf("[auth-go] %s [%s]", why, player.Username)
		sess.Close(false)
	}
	if ban, _ := s.db.ActiveBanForPlayer(ctx, player.PlayerID); ban != nil && ban.Expire.After(time.Now()) {
		if player.BanObjectID != ban.ObjectID {
			player.BanObjectID = ban.ObjectID
			_ = s.db.UpdateAccountCol(ctx, player.PlayerID, "ban_object_id", ban.ObjectID)
		}
		deny(ErrLoginBlockAccount, "account banned")
		return
	}
	if banned, _ := s.db.IsBanned(ctx, player); banned {
		deny(ErrLoginBlockAccount, "permanently banned")
		return
	}
	_ = s.db.UpdateAccountCol(ctx, player.PlayerID, "mac_address", macString(req.mac, ":", false))
	macB, ipB, _ := s.db.BanStatus(ctx, macString(req.mac, "", true), sess.IP)
	if macB || ipB {
		code := ErrLoginBlockAccount
		why := "MAC blocked"
		if ipB {
			code = ErrLoginBlockIP
			why = "IP blocked"
		}
		deny(code, why)
		return
	}
	if devID, _ := s.db.LatestPlayerDevice(ctx, player.PlayerID); devID != "" {
		if devBanned, why, _ := s.db.IsDeviceBanned(ctx, devID, sess.IP); devBanned {
			deny(ErrLoginBlockAccount, "device banned: "+why)
			return
		}
	}
	lvl := authLevel(player)
	hasAccess := (lvl > 0 && sv.ChannelOnlyGM) || (lvl >= 0 && !sv.ChannelOnlyGM)
	if !hasAccess {
		deny(ErrLoginTimeout2, "invalid access level")
		return
	}
	if player.Online {
		sess.Send(LoginAck(ErrLoginAlreadyLogin, 0, s.features(), player.PlayerID, player.Username, true))
		var other *pb.Session
		s.mu.Lock()
		for _, x := range s.sessions {
			if x != st && x.player != nil && x.player.PlayerID == player.PlayerID && x.sess != nil {
				other = x.sess
				break
			}
		}
		s.mu.Unlock()
		if other != nil {
			other.Send(AccountKickAck())
			other.Send(ServerMessageErrorAck(0x80001000))
			other.Close(true)
		} else {
			srv := int((player.Status >> 16) & 0xff)
			if srv == 0 || srv == 0xff {
				_ = s.db.UpdateAccountCol(ctx, player.PlayerID, "online", false)
			} else {
				_ = s.kickGameAnywhere(ctx, player.PlayerID, srv)
			}
		}
		sess.Close(false)
		return
	}
	if player.BanObjectID > 0 {
		if exp, _ := s.db.AccountBanExpire(ctx, player.BanObjectID); exp != nil && exp.After(time.Now()) {
			deny(ErrLoginBlockAccount, "account with active ban")
			return
		}
	}

	enterTok := ticket.MintEnterTicket(s.ticketSecret, player.PlayerID, ticket.EnterTTL, time.Now())
	sess.SendText(map[string]string{
		"t":      "enterTicket",
		"pid":    strconv.FormatInt(player.PlayerID, 10),
		"ticket": enterTok,
	})
	sess.Send(LoginAck(ErrSuccess, ValidateKey(player.PlayerID, sess.SessionID, req.hwSpec0), s.features(), player.PlayerID, player.Username, true))
	sess.Send(PointCashAck(0, player.Cash, player.Gold, player.Tags))
	if player.ClanID > 0 && s.meta != nil {
		s.meta.OnClanMemberInfo(ctx, sess, player.PlayerID, player.ClanID)
	}
	player.Status = statusAuth
	player.Online = true
	_ = s.db.UpdateAccountCol(ctx, player.PlayerID, "status", int64(statusAuth))
	_ = s.db.UpdateAccountCol(ctx, player.PlayerID, "online", true)
	s.logger.Printf("[auth-go] Account User: %s, Player UID: %d, Connected", player.Username, player.PlayerID)
}

func (s *Server) onPacket(ctx context.Context, sess *pb.Session, st *authState, opcode uint16, r *pb.Reader, raw []byte) {
	switch opcode {
	case 1281:
		req, err := readLoginReq(r, raw)
		if err != nil {
			sess.Close(true)
			return
		}
		s.handleLogin(ctx, sess, st, req)
	case 1060:
		if st.player != nil {
			sess.Send(PointCashAck(0, st.player.Cash, st.player.Gold, st.player.Tags))
		}
	case 1059, 2399:
		s.reloadServerDataThrottled(ctx)
		srvCounts, _, _ := s.db.OnlineCounts(ctx)
		s.mu.Lock()
		srvs := append([]ServerEntry(nil), s.servers...)
		chs := append([]ChannelEntry(nil), s.channels...)
		sessCnt := len(s.sessions)
		s.mu.Unlock()
		for i := range srvs {
			if srvs[i].ID == 0 {
				srvs[i].LastPlayers = sessCnt
			} else {
				srvs[i].LastPlayers = srvCounts[srvs[i].ID]
			}
		}
		if pkt, err := GameServerStateAck(srvs, chs); err == nil {
			sess.Send(pkt)
		}
	case 2332:
		sid, err := r.ReadSignedD()
		if err != nil || st.player == nil || sid <= 0 {
			return
		}
		if time.Since(st.lastChannelList) < time.Second {
			return
		}
		_, chCounts, _ := s.db.OnlineCounts(ctx)
		s.mu.Lock()
		var srv ServerEntry
		var foundSrv bool
		for _, sv := range s.servers {
			if sv.ID == int(sid) {
				srv = sv
				foundSrv = true
				break
			}
		}
		var list []ChannelEntry
		for _, ch := range s.channels {
			if ch.ServerID == int(sid) {
				ch.TotalPlayers = chCounts[fmt.Sprintf("%d:%d", ch.ServerID, ch.ID)]
				list = append(list, ch)
			}
		}
		s.mu.Unlock()
		if foundSrv && len(list) == 11 {
			sess.Send(ChannelListAck(srv, list))
		}
		st.lastChannelList = time.Now()
	case 2328:
		sess.Send(UserLeaveAck(0))
		sess.Close(false)
	case 2309:
		// keep alive
	case 2316:
		if st.player != nil && s.meta != nil {
			s.meta.OnGetUserInfo(ctx, sess, st.player.PlayerID)
		}
	case 2318:
		if st.player != nil && s.meta != nil {
			s.meta.OnGetInvenInfo(ctx, sess, st.player.PlayerID)
		}
	case 2320:
		if st.player != nil && s.meta != nil {
			s.meta.OnGetOption(ctx, sess, st.player.PlayerID)
		}
	default:
		s.logger.Printf("[auth-go] unhandled opcode %d (%db) session %d", opcode, len(raw), sess.SessionID)
	}
}
