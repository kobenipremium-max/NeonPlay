package game

import (
	"context"
	"crypto/md5"
	"encoding/binary"
	"encoding/hex"
	"encoding/json"
	"fmt"
	"log"
	"net"
	"os"
	"path/filepath"
	"sort"
	"strconv"
	"strings"
	"sync"
	"sync/atomic"
	"time"

	"github.com/gorilla/websocket"

	"pb-go/internal/auth"
	"pb-go/internal/config"
	"pb-go/internal/db"
	matchsrv "pb-go/internal/match/server"
	"pb-go/internal/proto/pb"
	"pb-go/internal/shared"
	"pb-go/internal/ticket"
)

type PlayerRankInfo struct {
	ID          int
	OnNextLevel int
	OnGoldUp    int
	OnAllExp    int
}

type Manager struct {
	Ctx          context.Context
	Cfg          *config.Config
	DB           *db.DB
	Data         *shared.DataStore
	Shop         *shared.ShopStore
	Maps         *MapStore
	Tr           *shared.Translator
	ChatFilter   *ChatFilter
	MatchSrv     MatchBridge
	TicketSecret []byte
	Logger       *log.Logger
	Ranks        map[int]PlayerRankInfo

	mu           sync.RWMutex
	servers      map[int]*GameServer
	channels     map[int][]*ChannelModel
	clients      map[int64]*GameClient
	accounts     map[int64]*shared.Account
	entering     map[int64]bool
	mutes        map[int64]int64
	botSim       *BotSim
	externalBots map[string]struct{}
	sessSeq      atomic.Uint32
	shopMD5      string

	ClanMu       sync.Mutex
	ClanMatches  []*ClanTeam
	ClanMatchSeq int
}

func NewManager(ctx context.Context, cfg *config.Config, database *db.DB, data *shared.DataStore, shop *shared.ShopStore, tr *shared.Translator, mSrv MatchBridge, sec []byte, logger *log.Logger) *Manager {
	if logger == nil {
		logger = log.Default()
	}
	cf := NewChatFilter()
	cf.Load(cfg.ConfigDir)
	return &Manager{
		Ctx:          ctx,
		Cfg:          cfg,
		DB:           database,
		Data:         data,
		Shop:         shop,
		Maps:         NewMapStore(),
		Tr:           tr,
		ChatFilter:   cf,
		MatchSrv:     mSrv,
		TicketSecret: sec,
		Logger:       logger,
		Ranks:        make(map[int]PlayerRankInfo),
		servers:      make(map[int]*GameServer),
		channels:     make(map[int][]*ChannelModel),
		clients:      make(map[int64]*GameClient),
		accounts:     make(map[int64]*shared.Account),
		entering:     make(map[int64]bool),
		mutes:        make(map[int64]int64),
	}
}

type GameServer struct {
	ServerID int
	Row      db.ServerRow
	Mgr      *Manager
	ln       net.Listener
}

func (m *Manager) Start(ctx context.Context) error {
	list, err := os.ReadFile(filepath.Join(m.Cfg.ConfigDir, "external-bot-usernames.txt"))
	if err != nil && !os.IsNotExist(err) {
		return fmt.Errorf("read external bot roster: %w", err)
	}
	m.externalBots = make(map[string]struct{})
	for _, username := range strings.Fields(string(list)) {
		m.externalBots[strings.ToLower(username)] = struct{}{}
	}
	if err := m.Maps.LoadMaps(ctx, m.DB.Pool); err != nil {
		return err
	}
	m.loadPlayerRanks(ctx)
	m.LoadProfileData(ctx)
	m.LoadClanRanks(ctx)
	m.LoadPermissions(ctx)
	rows, err := m.DB.SystemServers(ctx)
	if err != nil {
		return err
	}
	for _, r := range rows {
		if r.ID < 1 {
			continue
		}
		chs, err := LoadChannels(ctx, m.DB.Pool, r.ID)
		if err != nil {
			return err
		}
		m.mu.Lock()
		m.channels[r.ID] = chs
		gs := &GameServer{ServerID: r.ID, Row: r, Mgr: m}
		m.servers[r.ID] = gs
		m.mu.Unlock()
		m.Logger.Printf("[pb-game] loaded server #%d (%s) with %d channels", r.ID, r.Name, len(chs))
	}
	StartBugRetention(ctx, m)
	pop := 1100
	if raw := strings.TrimSpace(os.Getenv("PB_BOT_POPULATION")); raw != "" {
		if n, err := strconv.Atoi(raw); err == nil {
			pop = n
		}
	}
	if pop > 3000 {
		pop = 3000
	}
	if pop > 0 {
		m.StartBotSim(ctx, pop)
	}
	return nil
}

func (m *Manager) loadPlayerRanks(ctx context.Context) {
	if m.DB == nil || m.DB.Pool == nil {
		return
	}
	rows, err := m.DB.Pool.Query(ctx, `SELECT id, COALESCE(on_next_level,0), COALESCE(on_gold_up,0), COALESCE(on_all_exp,0) FROM system_player_ranks`)
	if err != nil {
		m.Logger.Printf("[pb-game] system_player_ranks unavailable: %v", err)
		return
	}
	defer rows.Close()
	ranks := make(map[int]PlayerRankInfo)
	for rows.Next() {
		var r PlayerRankInfo
		if err := rows.Scan(&r.ID, &r.OnNextLevel, &r.OnGoldUp, &r.OnAllExp); err == nil {
			ranks[r.ID] = r
		}
	}
	if len(ranks) > 0 {
		m.mu.Lock()
		m.Ranks = ranks
		m.mu.Unlock()
		m.Logger.Printf("[pb-game] loaded %d player ranks", len(ranks))
	}
}

func (m *Manager) HostedServerIDs() []int {
	m.mu.RLock()
	defer m.mu.RUnlock()
	out := make([]int, 0, len(m.servers))
	for id := range m.servers {
		out = append(out, id)
	}
	return out
}

func (m *Manager) HostsGameServer(id int) bool {
	m.mu.RLock()
	defer m.mu.RUnlock()
	_, ok := m.servers[id]
	return ok
}

func (m *Manager) AcceptWebSocketFor(serverID int) func(ws *websocket.Conn, ip string) {
	return func(ws *websocket.Conn, ip string) {
		m.mu.RLock()
		gs := m.servers[serverID]
		m.mu.RUnlock()
		if gs == nil {
			_ = ws.Close()
			return
		}
		sessID := m.sessSeq.Add(1)
		cl := &GameClient{
			Mgr:       m,
			ServerID:  serverID,
			SessionID: sessID,
			IP:        ip,
		}
		pb.ServeWebSocket(ws, pb.SessionConfig{
			SessionID:      sessID,
			RemoteIP:       ip,
			FirstPacketIDs: nil, // Game allows any non-zero first opcode
			IdleKickMin:    m.Cfg.IdleKickMin,
			Logger:         func(msg string) { m.Logger.Printf("[pb-game-ws] %s", msg) },
		}, cl)
	}
}

func (m *Manager) GetAccount(pid int64) *shared.Account {
	m.mu.RLock()
	defer m.mu.RUnlock()
	return m.accounts[pid]
}

func (m *Manager) GetClient(pid int64) *GameClient {
	m.mu.RLock()
	defer m.mu.RUnlock()
	return m.clients[pid]
}

func (m *Manager) FindPlayerByNick(nick string) *shared.Account {
	m.mu.RLock()
	defer m.mu.RUnlock()
	for _, a := range m.accounts {
		if a != nil && strings.EqualFold(a.Nickname, nick) {
			return a
		}
	}
	return nil
}

func (m *Manager) FindRealOnlineByNick(nick string) *shared.Account {
	m.mu.RLock()
	defer m.mu.RUnlock()
	for _, cl := range m.clients {
		if cl != nil && cl.Player != nil && !cl.Player.IsBotSim && strings.EqualFold(cl.Player.Nickname, nick) {
			return cl.Player
		}
	}
	return nil
}

func (m *Manager) FindRealBySessionID(sid uint32) *shared.Account {
	m.mu.RLock()
	defer m.mu.RUnlock()
	for _, cl := range m.clients {
		if cl != nil && cl.Player != nil && !cl.Player.IsBotSim && cl.SessionID == sid {
			return cl.Player
		}
	}
	return nil
}

func (m *Manager) Send(a *shared.Account, b []byte) {
	if a == nil || len(b) == 0 {
		return
	}
	m.SendAccountID(a.PlayerID, b)
}

func (m *Manager) SendAccount(a *shared.Account, b []byte) {
	m.Send(a, b)
}

func (m *Manager) SendAccountID(pid int64, b []byte) {
	m.mu.RLock()
	cl := m.clients[pid]
	m.mu.RUnlock()
	if cl != nil && cl.Session != nil {
		cl.Session.Send(b)
	}
}

func (m *Manager) UpdateStatus(a *shared.Account) {
	m.UpdateAccountStatus(a)
}

func (m *Manager) UpdateAccountStatus(a *shared.Account) {
	if a == nil || a.IsBotSim || m.DB == nil || m.DB.Pool == nil {
		return
	}
	shared.Update1(m.Ctx, m.DB.Pool, "accounts", "status", int64(a.Status.Buffer()), "player_id", a.PlayerID)
	m.SyncPlayerToFriends(a)
	if a.ClanID > 0 {
		m.UpdateClanOnlineStatus(a, true)
	}
}

func (m *Manager) GetChannel(serverID, channelID int) *ChannelModel {
	m.mu.RLock()
	chs := m.channels[serverID]
	m.mu.RUnlock()
	for _, ch := range chs {
		if ch.ID == channelID {
			return ch
		}
	}
	return nil
}

func (m *Manager) GetClan(clanID int) shared.ClanModel {
	if clanID <= 0 {
		return shared.DefaultClanModel()
	}
	return shared.GetClanDB(m.Ctx, m.DB.Pool, clanID)
}

func (m *Manager) ClanOnlineMembers(clanID int) []*shared.Account {
	if clanID <= 0 {
		return nil
	}
	m.mu.RLock()
	defer m.mu.RUnlock()
	var out []*shared.Account
	for _, cl := range m.clients {
		if cl != nil && cl.Player != nil && !cl.Player.IsBotSim && cl.Player.ClanID == clanID {
			out = append(out, cl.Player)
		}
	}
	return out
}

func (m *Manager) SendToClan(clanID int, pkt []byte) {
	for _, a := range m.ClanOnlineMembers(clanID) {
		m.SendAccount(a, pkt)
	}
}

func (m *Manager) UpdateClanOnlineStatus(p *shared.Account, online bool) {
	if p == nil || p.IsBotSim || p.ClanID <= 0 {
		return
	}
	st := clanStatusU64(p.Status.Buffer(), online)
	pkt := pb.NewWriter(20).WriteH(851).WriteI64(p.PlayerID).WriteQ(st).Bytes()
	m.SendToClan(p.ClanID, pkt)
}

func (m *Manager) BroadcastLobby(ch *ChannelModel, pkt []byte) {
	if ch == nil || len(pkt) == 0 {
		return
	}
	for _, a := range ch.LobbySnapshot() {
		m.SendAccount(a, pkt)
	}
}

func (m *Manager) BroadcastAll(pkt []byte) {
	m.mu.RLock()
	cls := make([]*GameClient, 0, len(m.clients))
	for _, cl := range m.clients {
		cls = append(cls, cl)
	}
	m.mu.RUnlock()
	for _, cl := range cls {
		if cl.Session != nil {
			cl.Session.Send(pkt)
		}
	}
}

func (m *Manager) StatsSnapshot() (online, rooms int) {
	m.mu.RLock()
	online = len(m.clients)
	for _, chs := range m.channels {
		for _, ch := range chs {
			rooms += len(ch.RoomsSnapshot())
		}
	}
	m.mu.RUnlock()
	return online, rooms
}

type LiveMatchInfo struct {
	ServerID    int    `json:"serverId"`
	ChannelID   int    `json:"channelId"`
	RoomID      int    `json:"roomId"`
	RoomKey     string `json:"roomKey"`
	Name        string `json:"name"`
	MapID       int    `json:"mapId"`
	MapName     string `json:"mapName"`
	Mode        string `json:"mode"`
	Players     int    `json:"players"`
	MaxPlayers  int    `json:"maxPlayers"`
	RedScore    int    `json:"redScore"`
	BlueScore   int    `json:"blueScore"`
	State       string `json:"state"`
	IsBot       bool   `json:"isBot"`
	HasPassword bool   `json:"hasPassword"`
}

func roomModeLabel(roomType int, isBot bool) string {
	if isBot {
		return "AI Training"
	}
	switch roomType {
	case RoomCondBomb:
		return "Bomb Mission"
	case RoomCondDestroy:
		return "Destroy"
	case RoomCondAnnihilation:
		return "Annihilation"
	case RoomCondDefense:
		return "Defense"
	case RoomCondFreeForAll:
		return "Free For All"
	case RoomCondBoss:
		return "Dino Escape"
	case RoomCondCrossCounter:
		return "Cross Counter"
	case RoomCondStepUp:
		return "Step Up"
	case RoomCondTutorial:
		return "Tutorial"
	case RoomCondDomination:
		return "Domination"
	case RoomCondGlass:
		return "Glass"
	default:
		return "Deathmatch"
	}
}

func (m *Manager) LiveMatches() ([]LiveMatchInfo, int) {
	m.mu.RLock()
	realOnline := len(m.clients)
	sim := m.botSim
	chs := make([]*ChannelModel, 0, 8)
	for _, list := range m.channels {
		chs = append(chs, list...)
	}
	m.mu.RUnlock()
	online := realOnline
	if sim != nil {
		online += m.BotSimCount()
	}

	var rooms []*RoomModel
	for _, ch := range chs {
		if ch != nil {
			rooms = append(rooms, ch.RoomsSnapshot()...)
		}
	}

	out := make([]LiveMatchInfo, 0, len(rooms))
	for _, rm := range rooms {
		if rm == nil {
			continue
		}
		rm.Mu.Lock()
		if rm.Destroyed {
			rm.Mu.Unlock()
			continue
		}
		players := 0
		for i := 0; i < 16; i++ {
			if rm.Slots[i] != nil && rm.Slots[i].PlayerID > 0 {
				players++
			}
		}
		if players == 0 {
			rm.Mu.Unlock()
			continue
		}
		stateStr := "waiting"
		switch rm.State {
		case RoomStateBATTLE:
			stateStr = "playing"
		case RoomStateLOADING, RoomStateRENDEZVOUS, RoomStatePRE_BATTLE, RoomStateBATTLE_READY:
			stateStr = "loading"
		}
		isBot := rm.IsBotMode()
		redScore, blueScore := rm.FrKills, rm.CtKills
		if rm.RoomType == RoomCondBomb || rm.RoomType == RoomCondAnnihilation || rm.RoomType == RoomCondDestroy || rm.RoomType == RoomCondDefense {
			redScore, blueScore = rm.FrRounds, rm.CtRounds
		}
		maxPlayers := rm.CountMaxSlots
		if maxPlayers <= 0 {
			maxPlayers = 16
		}
		roomKey := ""
		if stateStr == "playing" || stateStr == "loading" {
			roomKey = matchsrv.RoomKeyString(rm.UniqueRoomID, rm.Seed)
		}
		info := LiveMatchInfo{
			ServerID:    rm.ServerID,
			ChannelID:   rm.ChannelID,
			RoomID:      rm.RoomID,
			RoomKey:     roomKey,
			Name:        rm.Name,
			MapID:       rm.MapID,
			MapName:     rm.MapName,
			Mode:        roomModeLabel(rm.RoomType, isBot),
			Players:     players,
			MaxPlayers:  maxPlayers,
			RedScore:    redScore,
			BlueScore:   blueScore,
			State:       stateStr,
			IsBot:       isBot,
			HasPassword: len(rm.Password) > 0 || (rm.Flag&StageFlagPASSWORD) != 0,
		}
		rm.Mu.Unlock()
		out = append(out, info)
	}

	rankState := func(s string) int {
		switch s {
		case "playing":
			return 0
		case "loading":
			return 1
		default:
			return 2
		}
	}
	sort.Slice(out, func(i, j int) bool {
		ri, rj := rankState(out[i].State), rankState(out[j].State)
		if ri != rj {
			return ri < rj
		}
		if out[i].Players != out[j].Players {
			return out[i].Players > out[j].Players
		}
		return out[i].RoomID < out[j].RoomID
	})
	return out, online
}

func (m *Manager) KickPlayer(pid int64) bool {
	m.mu.RLock()
	cl := m.clients[pid]
	m.mu.RUnlock()
	if cl == nil || cl.Session == nil || cl.Session.IsClosed() {
		return false
	}
	cl.Session.Send(auth.AccountKickAck())
	cl.Session.Send(auth.ServerMessageErrorAck(0x80001000))
	time.AfterFunc(1*time.Second, func() { cl.Session.Close(true) })
	return true
}

func (m *Manager) SyncWallet(pid int64, gold, cash int, vipTier *int) {
	m.mu.RLock()
	cl := m.clients[pid]
	a := m.accounts[pid]
	m.mu.RUnlock()
	if a == nil {
		return
	}
	a.Mu.Lock()
	a.Gold = gold
	a.Cash = cash
	if vipTier != nil {
		a.CafePC = *vipTier
	}
	tags := a.Tags
	a.Mu.Unlock()
	if cl != nil && cl.Session != nil {
		cl.Session.Send(auth.PointCashAck(0, cash, gold, tags))
	}
}

func (m *Manager) SyncProfile(pid int64, gold, cash, ribbon, ensign, medal, master int, titleFlags *uint64, titleSlots *int) {
	m.mu.RLock()
	cl := m.clients[pid]
	a := m.accounts[pid]
	m.mu.RUnlock()
	if a == nil {
		return
	}
	a.Mu.Lock()
	a.Gold = gold
	a.Cash = cash
	a.Ribbon = ribbon
	a.Ensign = ensign
	a.Medal = medal
	a.MasterMedal = master
	if a.Title != nil {
		if titleFlags != nil {
			a.Title.Flags |= *titleFlags
		}
		if titleSlots != nil && *titleSlots > a.Title.Slots {
			a.Title.Slots = *titleSlots
		}
	}
	tags := a.Tags
	medalPkt := MedalInfoAck(a)
	titlePkt := TitleInfoAck(a)
	granted := m.EnsureOwnedTitleAwardsLocked(m.Ctx, a, m.Cfg.Now())
	var invPkt []byte
	if len(granted) > 0 {
		invPkt = InventoryGetInfoAck(0, a, granted)
	}
	a.Mu.Unlock()
	if cl != nil && cl.Session != nil {
		cl.Session.Send(auth.PointCashAck(0, cash, gold, tags))
		cl.Session.Send(medalPkt)
		if len(invPkt) > 0 {
			cl.Session.Send(invPkt)
		}
		if len(titlePkt) > 0 {
			cl.Session.Send(titlePkt)
		}
	}
}

func (m *Manager) GrantItemLive(pid int64, itemID int, name string, durSec uint32) (handled bool, ok bool) {
	return m.GrantPermanentOrTimedItemLive(pid, itemID, name, shared.ItemEquipDurable, durSec)
}

func (m *Manager) GrantPermanentOrTimedItemLive(pid int64, itemID int, name string, equip int, count uint32) (handled bool, ok bool) {
	m.mu.RLock()
	cl := m.clients[pid]
	a := m.accounts[pid]
	m.mu.RUnlock()
	if a == nil {
		return false, false
	}
	now := m.Cfg.Now()
	pool := m.dbPool()
	a.Mu.Lock()
	model := shared.NewItemsModel(itemID, name, equip, count)
	ok = createItemModel(m.Ctx, pool, m.Shop, now, model, a)
	var invPkt, charaPkt []byte
	if ok {
		invPkt = InventoryGetInfoAck(0, a, []*shared.ItemsModel{model})
		if itemID/100000 == 6 && a.Character.GetCharacter(itemID) == nil {
			if ch := createCharacterWithPool(m.Ctx, pool, now, a, model, model.Name); ch != nil {
				charaPkt = CreateCharaAck(0, 3, ch, a)
			}
		}
	}
	a.Mu.Unlock()
	if cl != nil {
		if len(invPkt) > 0 {
			cl.sendPacket(invPkt)
		}
		if len(charaPkt) > 0 {
			cl.sendPacket(charaPkt)
		}
	}
	return true, ok
}

func (m *Manager) SyncAccountLive(pid int64, rank, exp, accessLevel *int, nickname *string) {
	m.mu.RLock()
	cl := m.clients[pid]
	a := m.accounts[pid]
	m.mu.RUnlock()
	if a == nil {
		return
	}
	a.Mu.Lock()
	prevRank := a.Rank
	if rank != nil {
		a.Rank = *rank
	}
	if exp != nil {
		a.Exp = *exp
	}
	if accessLevel != nil {
		a.Access = *accessLevel
	}
	if nickname != nil && *nickname != "" {
		a.Nickname = *nickname
	}
	newRank := a.Rank
	basicPkt := MyInfoBasicAck(a, a.Clan)
	a.Mu.Unlock()
	if cl != nil && cl.Session != nil {
		if rank != nil && newRank != prevRank {
			pkt := pb.NewWriter(24).
				WriteH(2343).
				WriteD(uint32(newRank)).
				WriteD(uint32(prevRank)).
				WriteD(0).
				Zeros(6).
				Bytes()
			cl.Session.Send(pkt)
		}
		if len(basicPkt) > 0 {
			cl.Session.Send(basicPkt)
		}
	}
}

func (m *Manager) RemoveItemLive(pid int64, objectID int64) {
	m.mu.RLock()
	cl := m.clients[pid]
	a := m.accounts[pid]
	m.mu.RUnlock()
	if a == nil {
		return
	}
	a.Mu.Lock()
	idx := -1
	for i, it := range a.Inventory.Items {
		if it.ObjectID == objectID {
			idx = i
			break
		}
	}
	if idx >= 0 {
		a.Inventory.Items = append(a.Inventory.Items[:idx], a.Inventory.Items[idx+1:]...)
	}
	a.Mu.Unlock()
	if cl != nil && idx >= 0 {
		cl.sendPacket(pb.NewWriter(12).WriteH(1059).WriteD(1).WriteD(uint32(objectID)).Bytes())
	}
}

func (m *Manager) ReloadShopLive(ctx context.Context) (goods int, items int, notified int) {
	if m == nil || m.Shop == nil || m.DB == nil || m.DB.Pool == nil {
		return 0, 0, 0
	}
	m.Shop.LoadShop(ctx, m.DB.Pool, m.Cfg.Now())
	return m.BroadcastShopLive()
}

func (m *Manager) BroadcastShopLive() (goods int, items int, notified int) {
	if m == nil || m.Shop == nil {
		return 0, 0, 0
	}
	m.Shop.Mu.RLock()
	goods = len(m.Shop.Buyable)
	items = len(m.Shop.All)
	ver := m.Shop.CatalogVersion
	m.Shop.Mu.RUnlock()

	now := time.Now()
	if m.Cfg != nil {
		now = m.Cfg.Now()
	}
	tagPkt := ShopTagInfoAck()
	sailPkt := SaillistAck(true, now)
	normalPkts := append(FullCatalog(m.Shop, &shared.Account{CafePC: 0}, true), tagPkt, sailPkt)
	cafePkts := append(FullCatalog(m.Shop, &shared.Account{CafePC: 1}, true), tagPkt, sailPkt)

	m.mu.RLock()
	cls := make([]*GameClient, 0, len(m.clients))
	for _, cl := range m.clients {
		cls = append(cls, cl)
	}
	m.mu.RUnlock()

	for _, cl := range cls {
		if cl == nil || cl.Player == nil || cl.Player.IsBotSim {
			continue
		}
		if cl.Session == nil && cl.sendHook == nil {
			continue
		}
		cl.Player.Mu.Lock()
		isCafe := cl.Player.CafePC != 0
		cl.Player.LoadedShop = true
		cl.Player.ShopCatalogVer = ver
		cl.Player.Mu.Unlock()

		pkts := normalPkts
		if isCafe {
			pkts = cafePkts
		}
		for _, pkt := range pkts {
			cl.sendPacket(pkt)
		}
		notified++
	}
	return goods, items, notified
}

func (m *Manager) BroadcastAnnouncement(msg string) int {
	if m == nil || strings.TrimSpace(msg) == "" {
		return 0
	}
	m.mu.RLock()
	cnt := len(m.clients)
	m.mu.RUnlock()
	m.BroadcastAll(auth.AnnounceAck(msg))
	return cnt
}

func (m *Manager) OnlinePlayerIDs() map[int64]bool {
	m.mu.RLock()
	defer m.mu.RUnlock()
	out := make(map[int64]bool, len(m.clients))
	for pid := range m.clients {
		out[pid] = true
	}
	return out
}

func (m *Manager) SyncPlayerToFriends(p *shared.Account) {
	if p == nil || p.IsBotSim {
		return
	}
	for _, f := range p.Friends {
		if f.State != 0 || f.Removed {
			continue
		}
		if fc := m.GetClient(f.PlayerID); fc != nil && fc.Player != nil {
			if idx := friendIndex(fc.Player.Friends, p.PlayerID); idx >= 0 {
				fc.Session.Send(m.BuildFriendChangeAck(m.Ctx, 4, idx, &fc.Player.Friends[idx], 0, false))
			}
		}
	}
}

func (m *Manager) ShopDatMD5() string {
	m.mu.RLock()
	v := m.shopMD5
	m.mu.RUnlock()
	if v != "" {
		return v
	}
	sumHex := "D41D8CD98F00B204E9800998ECF8427E"
	if b, err := os.ReadFile(filepath.Join(m.Cfg.DataDir, "Raws", "Shop.dat")); err == nil {
		h := md5.Sum(b)
		sumHex = strings.ToUpper(hex.EncodeToString(h[:]))
	}
	m.mu.Lock()
	m.shopMD5 = sumHex
	m.mu.Unlock()
	return sumHex
}

func (m *Manager) SocialCallbacks() auth.MetaSocialCallbacks {
	return auth.MetaSocialCallbacks{
		FriendInfoAck: func(ctx context.Context, friends []shared.FriendModel, notifyOnline bool) ([]byte, error) {
			return m.BuildFriendInfoAck(ctx, friends, notifyOnline), nil
		},
		NoteListAck: func(ctx context.Context, playerID int64) ([]byte, error) {
			return BuildNoteListAck(ctx, m.dbPool(), m.Cfg.Now(), playerID), nil
		},
		ClanMemberInfo: func(ctx context.Context, acc *shared.Account) []byte {
			return ClanMemberInfoAckBytes(ctx, m.dbPool(), acc)
		},
		RefreshAccount: func(ctx context.Context, acc *shared.Account, online bool) {
			if online {
				m.SyncPlayerToFriends(acc)
				m.UpdateClanOnlineStatus(acc, true)
			}
		},
	}
}

func roomIDOf(p *shared.Account) int {
	if rm := roomOf(p); rm != nil {
		return rm.RoomID
	}
	return -1
}

type GameClient struct {
	Mgr             *Manager
	ServerID        int
	SessionID       uint32
	IP              string
	Session         *pb.Session
	sendHook        func([]byte)
	Player          *shared.Account
	TicketPlayerID  int64
	Flood           FloodState
	LastWhisperFrom string
	IsLoading       bool
	InventoryOpen   bool
	MatchID         int
	MatchSlot       int
	lastCreatedRoom *RoomModel
	lastCreateBody  string
}

func (c *GameClient) Ctx() context.Context { return c.Mgr.Ctx }

func (c *GameClient) sendPacket(b []byte) {
	if c.sendHook != nil {
		c.sendHook(b)
		return
	}
	if c.Session != nil {
		c.Session.Send(b)
	}
}

func (c *GameClient) KeepIdle(s *pb.Session) bool {
	if c.Player == nil {
		return false
	}
	return roomOf(c.Player) != nil
}

func (c *GameClient) OnText(s *pb.Session, data []byte) {
	if c.Session == nil {
		c.Session = s
	}
	var msg struct {
		T      string `json:"t"`
		Ticket string `json:"ticket"`
	}
	if err := json.Unmarshal(data, &msg); err != nil {
		return
	}
	if (msg.T == "enter" || msg.T == "enterTicket") && msg.Ticket != "" {
		pid, err := ticket.ReadEnterTicket(c.Mgr.TicketSecret, msg.Ticket, c.Mgr.Cfg.Now())
		if err == nil && pid > 0 {
			c.TicketPlayerID = pid
		}
	}
}

func (c *GameClient) OnPacket(s *pb.Session, op uint16, r *pb.Reader, raw []byte) {
	if c.Session == nil {
		c.Session = s
	}
	switch op {
	case 2330:
		c.handleUserEnter(r)
	case 2334:
		c.handleSelectChannel(r)
	case 2332:
		c.handleChannelListReq()
	case 2399:
		c.handleGameServerState()
	case 2583:
		c.handleLobbyEnter()
	case 2561:
		c.handleLobbyLeave()
	case 2587:
		c.handleGetRoomList()
	case 2567:
		c.handleRoomInfoAdd(r)
	case 2309, 5145:
		return
	case 2328:
		c.Session.Send(UserLeaveAck())
		c.Session.Close(false)
	case 2307:
		c.Session.Send(LogoutAck())
		time.AfterFunc(time.Second, func() { c.Session.Close(true) })
	case 3329:
		c.handleInventoryEnter()
	case 3331:
		c.handleInventoryLeave()
	case 3672:
		c.handleRoomInfoEnter()
	case 3674:
		c.handleRoomInfoLeave()
	case 6149:
		c.handleChangeEquip(raw)
	case 1025:
		_, _ = r.ReadS(32)
		c.handleShopEnter()
	case 1027:
		c.handleShopLeave()
	case 1029:
		c.handleSailList(r)
	case 1045:
		c.handleBuyGoods(r)
	case 1048:
		c.handleGoodsGift(r)
	case 1056:
		c.handleAuthGift(r)
	case 3592:
		c.handleCreateRoom(r)
	case 3585:
		c.handleJoinRoom(r)
	case 3609:
		c.handlePersonalTeamChange(r)
	case 5123:
		c.handleReadyBattle(r)
	case 3657, 3658:
		c.handleLoadingStart(r)
	case 3665, 3666:
		c.handleGetUserEquipment(r)
	case 5129:
		c.handlePreStartBattle(r)
	case 5131:
		c.handleStartBattle()
	case 5146:
		c.handleSendPing(r)
	case 5137:
		c.handleRespawn(r)
	case 5135:
		c.handleDeath(r)
	case 5168:
		c.handleTimerSync(r)
	case 5156:
		c.handleBombInstall(r)
	case 5158:
		c.handleBombUninstall(r)
	case 5166:
		c.handleGeneratorInfo(r)
	case 5199:
		c.handleDevBomb(r)
	case 5133:
		c.handleGiveUpBattle()
	case 3604:
		c.handleChangeSlot(r)
	case 3640:
		c.handleChangeRoomInfo(r)
	case 3619:
		c.handleTotalTeamChange()
	case 3615:
		c.handleChangeLeader(r)
	case 3611:
		c.handleRequestMain()
	case 3850:
		c.handleReportSubmit(r)
	case 3852:
		c.handleReportTicketReq()
	case 5190:
		c.handleKickVoteStart(r)
	case 5194:
		c.handleKickVoteCast(r)
	case 9001:
		c.handleBugReport(r)
	case 9010:
		c.handleLeaderVoteStart(r)
	case 9014:
		c.handleLeaderVoteCast(r)
	case 1060:
		if c.Player != nil {
			c.Session.Send(auth.PointCashAck(0, c.Player.Cash, c.Player.Gold, c.Player.Tags))
		}
	case 1050:
		c.handleEquipItem(r)
	case 1047:
		c.handleItemAuth(r)
	case 1052:
		c.handleUseItem(r)
	case 1055:
		c.handleDeleteItem(r)
	case 3333:
		c.handleInventoryUpgrade()
	case 1076:
		c.handleRepairItem(r)
	case 6145:
		c.handleCharacterCreate(r)
	case 6151:
		c.handleCharacterDelete(r)
	case 3596:
		c.handleRoomPlayerInfo(r)
	case 1061, 1063, 1064:
		c.handleCheckNick(op, r)
	case 2326:
		c.handleCreateNick(r)
	case 2350:
		c.handleRecordInfoDB(r)
	case 2414:
		c.handleDailyRecord()
	case 2422, 2424, 2425, 2426:
		c.handleUserDetail(op, r)
	case 2447:
		c.handleUserSubtask(r)
	case 2376:
		c.handleTitleChange(r)
	case 2378:
		c.handleTitleEquip(r)
	case 2380:
		c.handleTitleRelease(r)
	case 1091:
		c.handleGiftVoucher(r)
	case 2384:
		c.handleChat(r)
	case 1826, 1828:
		c.handleWhisper(op, r)
	case 1811, 1818:
		c.handleFriendInvite(op, r)
	case 1816:
		c.handleFriendAccept(r)
	case 1820:
		c.handleFriendRemove(r)
	case 1921, 1930:
		c.handleNoteSend(op, r)
	case 1926:
		c.handleNoteRead(r)
	case 1928:
		c.handleNoteDelete(r)
	case 2360:
		c.handleMissionSelect(r)
	case 2364:
		c.handleMissionBuy(r)
	case 2366:
		c.handleMissionDelete(r)
	case 8709:
		c.handleQuestList()
	case 8705, 8707:
		c.Session.Send(pb.NewWriter(8).WriteH(op + 1).WriteD(0).Bytes())
	case 8449:
		if c.Player != nil {
			c.Session.Send(auth.SeasonChallengeInfoAck(c.Mgr.Data, c.Player))
		}
	case 8453, 8454:
		c.handleBuySeasonPass(r)
	case 2500:
		c.handleRandomBoxList(r)
	case 769:
		c.handleClanEnter()
	case 771:
		c.handleClanLeave()
	case 997, 999:
		c.handleClanList(r)
	case 800:
		c.handleClanDetail(r)
	case 1001:
		c.handleClanSimpleInfo(r)
	case 802:
		c.handleClanMemberContext()
	case 804:
		c.handleClanMemberList(r)
	case 806:
		c.handleClanCreate(r)
	case 808:
		c.handleCloseClan()
	case 810:
		c.handleCheckJoinAuthority(r)
	case 812:
		c.handleClanJoinRequest(r)
	case 814:
		c.handleClanCancelRequest()
	case 816:
		c.handleRequestContext()
	case 818:
		c.handleRequestList(r)
	case 820:
		c.handleRequestInfo(r)
	case 822:
		c.handleAcceptRequest(r)
	case 825:
		c.handleDenialRequest(r)
	case 828:
		c.handleClanSecession()
	case 830:
		c.handleDeportation(r)
	case 833:
		c.handleCommissionMaster(r)
	case 836:
		c.handleCommissionRole(r, 3, 2, 837, 838, clanNoteStaff, true)
	case 839:
		c.handleCommissionRole(r, 2, 3, 840, 841, clanNoteRegular, false)
	case 854:
		c.handleClanChat(r)
	case 856:
		c.handleCheckMark(r)
	case 858:
		c.handleReplaceClanText(r, "news", 859, 0x80001073)
	case 860:
		c.handleReplaceClanText(r, "info", 861, 0x80001074)
	case 868:
		c.handleReplaceManagement(r)
	case 877:
		c.handleRoomInvited(r)
	case 886:
		c.handlePageChat(r)
	case 888:
		c.handleClanInvite()
	case 890:
		c.handleClanInviteAccept(r)
	case 892:
		c.handleClanNote(r)
	case 916:
		c.handleCreateClanCondition()
	case 918:
		c.sendPacket(ErrAck(919, 0))
	case 6916:
		c.handleClanMatchList()
	case 6918:
		c.handleClanMatchCreate(r)
	case 6920:
		c.handleClanMatchJoin(r)
	case 6922:
		c.handleClanMatchLeave()
	case 6924:
		c.handleChangeOperation(r)
	case 6926:
		c.handleChangeMaxPer(r)
	case 6932:
		c.handleMatchmaking()
	case 6934:
		c.handleCancelMatchmaking()
	case 1954:
		c.handleClanMatchContext()
	case 1956:
		c.handleClanMatchResultList(r)
	case 7699:
		c.handleClanSeason()
	case 1041, 1043:
		c.handleGiftList()
	}
}

func (c *GameClient) OnClose(s *pb.Session, destroy bool) {
	p := c.Player
	if p == nil {
		return
	}
	if rm := roomOf(p); rm != nil {
		RemovePlayer(c.Mgr, rm, p, false, 0)
	}
	if ch := c.Mgr.GetChannel(p.ServerID, p.ChannelID); ch != nil {
		ch.RemovePlayer(p)
	}
	c.ReleaseClanMatchPlayer(p)
	c.Mgr.UpdateClanOnlineStatus(p, false)
	c.Mgr.mu.Lock()
	if cur := c.Mgr.clients[p.PlayerID]; cur == c {
		delete(c.Mgr.clients, p.PlayerID)
		delete(c.Mgr.accounts, p.PlayerID)
	}
	c.Mgr.mu.Unlock()
	p.IsOnline = false
	p.Connection = nil
	_, _ = c.Mgr.DB.Pool.Exec(c.Ctx(), "UPDATE accounts SET online = false WHERE player_id = $1", p.PlayerID)
}

func (c *GameClient) handleUserEnter(r *pb.Reader) {
	// Op 2330: C len, S(len) username, Q playerId
	uLen, err := r.ReadC()
	if err != nil {
		return
	}
	username, _ := r.ReadS(int(uLen))
	pid, err2 := r.ReadQ()
	if err2 != nil || pid <= 0 {
		c.Session.Send(UserEnterAck(0x80000000))
		c.Session.Close(true)
		return
	}
	if c.Player != nil || c.TicketPlayerID != pid {
		c.Session.Send(UserEnterAck(0x80000000))
		c.Session.Close(true)
		return
	}
	c.Mgr.mu.Lock()
	if c.Mgr.entering[pid] {
		c.Mgr.mu.Unlock()
		c.Session.Send(UserEnterAck(0x80000000))
		c.Session.Close(true)
		return
	}
	c.Mgr.entering[pid] = true
	c.Mgr.mu.Unlock()
	defer func() {
		c.Mgr.mu.Lock()
		delete(c.Mgr.entering, pid)
		c.Mgr.mu.Unlock()
	}()

	if c.Mgr.KickPlayer(pid) {
		c.Session.Send(UserEnterAck(0x80000000))
		c.Session.Close(true)
		return
	}

	now := c.Mgr.Cfg.Now()
	acc, err := shared.GetAccountDB(c.Ctx(), c.Mgr.DB.Pool, "player_id", pid, 31, false, now)
	if err != nil || acc == nil || (username != "" && acc.Username != username) || acc.Status.ServerID == 255 {
		c.Session.Send(UserEnterAck(0x80000000))
		c.Session.Close(true)
		return
	}
	acc.Connection = c
	acc.ServerID = c.ServerID
	acc.ChannelID = -1
	acc.Room = nil
	acc.SlotID = -1
	acc.SessionID = c.SessionID
	acc.IsOnline = true
	shared.GetAccountInfos(c.Ctx(), c.Mgr.DB.Pool, acc, 7935)
	shared.ValidateAuthLevel(c.Ctx(), c.Mgr.DB.Pool, acc)
	shared.LoadPlayerInventory(c.Ctx(), c.Mgr.DB.Pool, acc)
	shared.LoadPlayerMissions(c.Ctx(), c.Mgr.DB.Pool, c.Mgr.Data, now, acc)
	if acc.Event.LastQuestFinish == 0 && c.Mgr.Data.RunningQuestEvent(now) != nil && !acc.Mission.OwnsCardSet(13) {
		if sl := acc.Mission.FindFreeSlot(); sl >= 0 {
			acc.Mission.At(sl).CardSetID = 13
		}
	}
	shared.ValidatePlayerInventoryStatus(c.Ctx(), c.Mgr.DB.Pool, c.Mgr.Data, now, acc)
	acc.Clan = c.Mgr.GetClan(acc.ClanID)
	acc.Status.ServerID = uint8(c.ServerID & 0xff)

	c.Player = acc
	c.Mgr.mu.Lock()
	c.Mgr.clients[acc.PlayerID] = c
	c.Mgr.accounts[acc.PlayerID] = acc
	c.Mgr.mu.Unlock()

	shared.Update1(c.Ctx(), c.Mgr.DB.Pool, "accounts", "ip4_address", c.IP, "player_id", acc.PlayerID)
	_, _ = c.Mgr.DB.Pool.Exec(c.Ctx(), "UPDATE accounts SET online = true WHERE player_id = $1", acc.PlayerID)
	c.Mgr.UpdateAccountStatus(acc)

	acc.Mu.Lock()
	if _, _, rankSynced := c.Mgr.ApplyRankUpsLocked(c.Ctx(), acc, now); rankSynced && c.Mgr.DB != nil && c.Mgr.DB.Pool != nil {
		shared.UpdateDB(c.Ctx(), c.Mgr.DB.Pool, "accounts", "player_id", acc.PlayerID,
			[]string{"rank", "gold", "last_rank_update"},
			[]any{acc.Rank, acc.Gold, int64(acc.LastRankUpDate)})
	}
	_ = c.Mgr.EnsureOwnedTitleAwardsLocked(c.Ctx(), acc, now)
	acc.Mu.Unlock()

	// Exact packet order from gameServer.ts:144-150
	c.Session.Send(UserEnterAck(0))
	c.Session.Send(MyInfoBasicAck(acc, acc.Clan))
	c.Session.Send(InvItemDataAck(acc))
	c.Session.Send(auth.PointCashAck(0, acc.Cash, acc.Gold, acc.Tags))
	c.Session.Send(MyInfoRecordAck(acc))
	c.Session.Send(auth.GetCharaInfoAck(acc))
	c.Session.Send(ChangeInventoryAck(acc))
	if acc.Title != nil {
		c.Session.Send(TitleInfoAck(acc))
	}
	c.Session.Send(MedalInfoAck(acc))
	if acc.Mission != nil {
		c.Session.Send(QuestGetInfoAck(c.Mgr.Data, acc.Mission))
	}
}

func channelBlocked(p *shared.Account, ch *ChannelModel) bool {
	if p.IsGM() {
		return false
	}
	switch ch.Type {
	case 4:
		return p.ClanID == 0
	case 3:
		return p.Statistic != nil && shared.BCKDRatio(p.Statistic.Basic) > 40 && shared.BCKDRatio(p.Statistic.Season) > 40
	case 2:
		return p.Rank >= 4
	case 5:
		return p.Rank <= 25
	case -1:
		return true
	}
	return false
}

func (c *GameClient) handleSelectChannel(r *pb.Reader) {
	// Op 2334: skip(4), int16 chId
	if err := r.Skip(4); err != nil {
		return
	}
	rawCh, err := r.ReadH()
	if err != nil {
		return
	}
	chID := int(int16(rawCh))
	p := c.Player
	if p == nil || p.ChannelID >= 0 {
		return
	}
	ch := c.Mgr.GetChannel(c.ServerID, chID)
	if ch == nil {
		c.Session.Send(SelectChannelAck(0x80000000, c.ServerID, 0))
		return
	}
	if channelBlocked(p, ch) {
		c.Session.Send(SelectChannelAck(0x80000202, c.ServerID, 0))
		return
	}
	p.ServerID = ch.ServerID
	p.ChannelID = ch.ID
	ch.AddPlayer(&PlayerSession{SessionID: c.SessionID, PlayerID: p.PlayerID}, p)
	c.Session.Send(SelectChannelAck(0, p.ServerID, p.ChannelID))
	p.Status.ServerID = uint8(p.ServerID & 0xff)
	c.Mgr.UpdateAccountStatus(p)
	p.Status.ChannelID = uint8(p.ChannelID & 0xff)
	c.Mgr.UpdateAccountStatus(p)
}

func (c *GameClient) handleChannelListReq() {
	// Op 2332
	c.Mgr.mu.RLock()
	gs := c.Mgr.servers[c.ServerID]
	chs := c.Mgr.channels[c.ServerID]
	c.Mgr.mu.RUnlock()
	if gs == nil {
		return
	}
	entries := make([]auth.ChannelEntry, 0, len(chs))
	for _, ch := range chs {
		entries = append(entries, auth.ChannelEntry{
			ServerID:     ch.ServerID,
			ID:           ch.ID,
			Type:         ch.Type,
			TotalPlayers: ch.PlayersLen(),
		})
	}
	tp, _ := auth.ParseEnum(auth.SChannelType, gs.Row.Type)
	srvEntry := auth.ServerEntry{
		ID:             gs.Row.ID,
		State:          gs.Row.State,
		Host:           gs.Row.Host,
		Port:           gs.Row.Port,
		Type:           tp,
		MaxPlayers:     gs.Row.MaxPlayers,
		ChannelPlayers: gs.Row.ChannelPlayers,
		Gateway:        gs.Row.Gateway,
	}
	c.Session.Send(auth.ChannelListAck(srvEntry, entries))
}

func (c *GameClient) handleGameServerState() {
	// Op 2399
	rows, err := c.Mgr.DB.SystemServers(c.Ctx())
	if err != nil {
		return
	}
	var srvs []auth.ServerEntry
	var chs []auth.ChannelEntry
	for _, r := range rows {
		tp, _ := auth.ParseEnum(auth.SChannelType, r.Type)
		srvs = append(srvs, auth.ServerEntry{
			ID: r.ID, State: r.State, Host: r.Host, Port: r.Port, Type: tp, MaxPlayers: r.MaxPlayers,
			ChannelPlayers: r.ChannelPlayers, Gateway: r.Gateway,
		})
		for _, ch := range c.Mgr.channels[r.ID] {
			chs = append(chs, auth.ChannelEntry{ServerID: ch.ServerID, ID: ch.ID, Type: ch.Type, TotalPlayers: ch.PlayersLen()})
		}
	}
	if pkt, err := auth.GameServerStateAck(srvs, chs); err == nil {
		c.Session.Send(pkt)
	}
}

func (c *GameClient) handleLobbyEnter() {
	// Op 2583
	p := c.Player
	if p == nil {
		return
	}
	now := time.Now()
	p.Touch("lobbyEnter", now)
	ch := c.Mgr.GetChannel(p.ServerID, p.ChannelID)
	if p.ChannelID >= 0 && ch != nil {
		ch.AddPlayer(&PlayerSession{SessionID: c.SessionID, PlayerID: p.PlayerID}, p)
	}
	if rm := roomOf(p); rm != nil {
		rm.Mu.Lock()
		inBattleLoad := p.SlotID >= 0 && rm.State >= RoomStateLOADING && rm.Slots[p.SlotID].State >= SlotStateLOAD
		rm.Mu.Unlock()
		if inBattleLoad {
			c.Session.Send(LobbyEnterAck(0))
			return
		}
		RemovePlayer(c.Mgr, rm, p, false, 0)
	}
	c.Mgr.SyncPlayerToFriends(p)
	c.Session.Send(LobbyEnterAck(0))
	p.Mu.Lock()
	titlePkt := TitleInfoAck(p)
	medalPkt := MedalInfoAck(p)
	missionPkt := QuestGetInfoAck(c.Mgr.Data, p.Mission)
	p.Mu.Unlock()
	if len(titlePkt) > 0 {
		c.Session.Send(titlePkt)
	}
	c.Session.Send(medalPkt)
	if len(missionPkt) > 0 {
		c.Session.Send(missionPkt)
	}
}

func (c *GameClient) handleLobbyLeave() {
	// Op 2561
	p := c.Player
	if p == nil || p.Room != nil {
		return
	}
	ch := c.Mgr.GetChannel(p.ServerID, p.ChannelID)
	var errCode uint32
	if ch == nil || !ch.RemovePlayer(p) {
		errCode = 0x80000000
	}
	c.Session.Send(LobbyLeaveAck(errCode))
	if errCode == 0 {
		c.ReleaseClanMatchPlayer(p)
		p.LastRoomPage = 0
		p.LastPlayerPage = 0
		p.Status.ChannelID = 255
		c.Mgr.UpdateAccountStatus(p)
	} else {
		time.AfterFunc(time.Second, func() { c.Session.Close(true) })
	}
}

func lobbyPlayerEntry(a *shared.Account) []byte {
	w := pb.NewWriter(128).WriteD(a.SessionID).WriteD(a.Clan.Logo).WriteC(uint8(a.Clan.Effect))
	SyncU(w, a.Clan.Name, 34)
	w.WriteC(uint8(a.GetRank())).WriteC(0).WriteC(uint8(a.NickColor))
	SyncU(w, a.Nickname, 66)
	return w.WriteC(uint8(a.Config.Nations)).WriteC(0).WriteD(uint32(a.Equipment.NameCardID)).WriteC(uint8(a.Bonus.NickBorderColor)).WriteC(0).Bytes()
}

func roomListEntry(r *RoomModel) []byte {
	w := pb.NewWriter(80).WriteD(uint32(r.RoomID))
	SyncU(w, r.Name, 46)
	return w.WriteC(uint8(r.MapID)).WriteC(uint8(r.Rule)).WriteC(uint8(r.Stage)).WriteC(uint8(r.RoomType)).
		WriteC(uint8(r.State)).WriteC(uint8(r.GetVisiblePlayers())).WriteC(uint8(r.GetSlotCount())).
		WriteC(uint8(r.Ping)).WriteH(uint16(r.WeaponsFlag)).WriteD(uint32(r.GetFlag())).
		WriteH(0).WriteB(r.LeaderAddr[:]).WriteC(0).Bytes()
}

func (c *GameClient) handleGetRoomList() {
	// Op 2587
	p := c.Player
	if p == nil {
		return
	}
	now := c.Mgr.Cfg.Now()
	if p.DurationSince("roomList", now) < 1.0 {
		return
	}
	ch := c.Mgr.GetChannel(p.ServerID, p.ChannelID)
	if ch == nil {
		return
	}
	p.Touch("roomList", now)
	if p.IsGM() {
		c.Session.Send(LobbyChatAck(0, "Server", 5, false, GMMark))
	}
	if p.MissionCardBootstrap < 5 {
		p.MissionCardBootstrap++
		c.Session.Send(SaillistAck(false, now))
	}
	ch.RemoveEmptyRooms(5 * time.Second)
	rooms := ch.RoomsSnapshot()
	wait := ch.LobbySnapshot()

	rpages := (len(rooms) + 9) / 10
	ppages := (len(wait) + 7) / 8
	if p.LastRoomPage >= rpages {
		p.LastRoomPage = 0
	}
	if p.LastPlayerPage >= ppages {
		p.LastPlayerPage = 0
	}
	rs := p.LastRoomPage * 10
	if p.LastRoomPage > 0 {
		rs = p.LastRoomPage * 11
	}
	ps := p.LastPlayerPage * 8
	if p.LastPlayerPage > 0 {
		ps = p.LastPlayerPage * 9
	}
	var rBuf, pBuf []byte
	nR, nP := 0, 0
	for i := rs; i < len(rooms) && nR < 10; i++ {
		if rooms[i] != nil {
			rBuf = append(rBuf, roomListEntry(rooms[i])...)
			nR++
		}
	}
	for i := ps; i < len(wait) && nP < 8; i++ {
		if wait[i] != nil {
			pBuf = append(pBuf, lobbyPlayerEntry(wait[i])...)
			nP++
		}
	}
	rp := p.LastRoomPage
	pp := p.LastPlayerPage
	p.LastRoomPage++
	p.LastPlayerPage++
	c.Session.Send(RoomListAck(len(rooms), len(wait), rp, pp, nR, nP, rBuf, pBuf))
}

func (c *GameClient) handleRoomInfoAdd(r *pb.Reader) {
	// Op 2567: D roomId -> RoomInfoAddAck
	id, err := r.ReadSignedD()
	if err != nil {
		return
	}
	p := c.Player
	if p == nil {
		return
	}
	ch := c.Mgr.GetChannel(p.ServerID, p.ChannelID)
	if ch == nil {
		return
	}
	rm := ch.GetRoom(int(id))
	if rm != nil && rm.GetLeader() != nil {
		c.Session.Send(RoomInfoAddAck(rm))
	}
}

func (c *GameClient) handleRoomInfoEnter() {
	p := c.Player
	if p == nil {
		return
	}
	now := c.Mgr.Cfg.Now()
	if p.DurationSince("profileEnter", now) < 1.0 {
		return
	}
	if rm := roomOf(p); rm != nil {
		rm.Mu.Lock()
		rm.ChangeSlotState(p.SlotID, SlotStateINFO, false)
		stopCountDownBySlotLocked(rm, p.SlotID)
		rm.UpdateSlotsInfo()
		rm.Mu.Unlock()
	}
	c.Session.Send(RoomInfoEnterAck())
	p.Touch("profileEnter", now)
}

func (c *GameClient) handleRoomInfoLeave() {
	p := c.Player
	if p == nil {
		return
	}
	now := c.Mgr.Cfg.Now()
	if p.DurationSince("profileLeave", now) < 1.0 {
		return
	}
	if rm := roomOf(p); rm != nil {
		rm.Mu.Lock()
		rm.ChangeSlotState(p.SlotID, SlotStateNORMAL, true)
		rm.Mu.Unlock()
	}
	c.Session.Send(RoomInfoLeaveAck())
	p.Touch("profileLeave", now)
}

func (c *GameClient) handleSailList(r *pb.Reader) {
	// Op 1029
	clientMD5, _ := r.ReadS(32)
	p := c.Player
	if p == nil {
		return
	}
	if c.Mgr != nil && c.Mgr.Shop != nil {
		c.Mgr.Shop.Mu.RLock()
		ver := c.Mgr.Shop.CatalogVersion
		c.Mgr.Shop.Mu.RUnlock()
		if !p.LoadedShop || p.ShopCatalogVer != ver {
			p.LoadedShop = true
			p.ShopCatalogVer = ver
			for _, pkt := range FullCatalog(c.Mgr.Shop, p, true) {
				c.Session.Send(pkt)
			}
		}
	}
	c.Session.Send(ShopTagInfoAck())
	changed := c.Mgr.ShopDatMD5() != clientMD5
	c.Session.Send(SaillistAck(changed, c.Mgr.Cfg.Now()))
}

// CharChangeEquip121Parser + PROTOCOL_CHAR_CHANGE_EQUIP_REQ.Run (Op 6149).
func (c *GameClient) handleChangeEquip(raw []byte) {
	if len(raw) < 4 {
		return
	}
	b := raw[4:]
	o := 0
	need := func(n int) bool { return o+n <= len(b) }
	C := func() (int, bool) {
		if !need(1) {
			return 0, false
		}
		v := int(b[o])
		o++
		return v, true
	}
	H := func() (int, bool) {
		if !need(2) {
			return 0, false
		}
		v := int(binary.LittleEndian.Uint16(b[o : o+2]))
		o += 2
		return v, true
	}
	D := func() (int, bool) {
		if !need(4) {
			return 0, false
		}
		v := binary.LittleEndian.Uint32(b[o : o+4])
		o += 4
		if v > 2147483647 {
			return 0, true
		}
		return int(v), true
	}

	emoN, ok := C()
	if !ok || emoN > 6 {
		return
	}
	emo := make([]int, 0, emoN)
	for i := 0; i < emoN; i++ {
		v, ok1 := D()
		_, ok2 := D()
		if !ok1 || !ok2 {
			return
		}
		emo = append(emo, v)
	}
	ch6, ok := C()
	if !ok {
		return
	}
	changed6 := ch6 != 0
	acc, ok1 := D()
	_, ok2 := D()
	chAcc, ok3 := C()
	if !ok1 || !ok2 || !ok3 {
		return
	}
	changedAcc := chAcc != 0

	disN, ok := C()
	if !ok || disN > 39 {
		return
	}
	for i := 0; i < disN; i++ {
		if _, ok := D(); !ok {
			return
		}
	}
	if _, ok := H(); !ok {
		return
	}
	enN, ok := C()
	if !ok || enN > 39 {
		return
	}
	for i := 0; i < enN; i++ {
		if _, ok := D(); !ok {
			return
		}
	}
	if _, ok := H(); !ok {
		return
	}
	if _, ok := C(); !ok {
		return
	}

	pairs := make([]int, 18)
	for i := 0; i < 18; i++ {
		v, ok1 := D()
		_, ok2 := D()
		if !ok1 || !ok2 {
			return
		}
		pairs[i] = v
	}
	chChr, ok := C()
	if !ok {
		return
	}
	changedChar := chChr != 0

	itN, ok := C()
	if !ok || itN > 3 {
		return
	}
	items3 := make([]int, 0, itN)
	for i := 0; i < itN; i++ {
		v, ok1 := D()
		_, ok2 := D()
		if !ok1 || !ok2 {
			return
		}
		items3 = append(items3, v)
	}
	chIt, ok := C()
	if !ok {
		return
	}
	changedItems := chIt != 0

	slN, ok := C()
	if !ok || slN > 2 {
		return
	}
	slotsL := [2]int{}
	for i := 0; i < slN; i++ {
		v, ok := C()
		if !ok {
			return
		}
		slotsL[i] = v
	}

	p := c.Player
	if p == nil {
		return
	}
	p.Mu.Lock()
	e := p.Equipment
	inv := p.Inventory
	realID := func(id int) int {
		if it := inv.GetItem(id); it != nil {
			return it.ID
		}
		return 0
	}
	if len(p.Character.Characters) > 0 {
		if changedAcc && e.AccessoryID != acc {
			e.AccessoryID = realID(acc)
			shared.Update1(c.Ctx(), c.Mgr.DB.Pool, "player_equipments", "accesory_id", e.AccessoryID, "owner_id", p.PlayerID)
		}
		if changedChar {
			var cols []string
			var vals []any
			chara := pairs[8]
			ch := p.Character.GetCharacter(chara)
			cls := chara / 100000
			side := (chara % 100000) / 1000
			sp := chara / 1000
			if ch != nil && cls == 6 && (side == 1 || sp == 632) && slotsL[0] == ch.Slot {
				if e.CharaRedID != chara {
					e.CharaRedID = chara
					cols = append(cols, "chara_red_side")
					vals = append(vals, chara)
				}
			} else if ch != nil && cls == 6 && (side == 2 || sp == 664) && slotsL[1] == ch.Slot && e.CharaBlueID != chara {
				e.CharaBlueID = chara
				cols = append(cols, "chara_blue_side")
				vals = append(vals, chara)
			}
			wFields := []*int{&e.WeaponPrimary, &e.WeaponSecondary, &e.WeaponMelee, &e.WeaponExplosive, &e.WeaponSpecial}
			wCols := []string{"weapon_primary", "weapon_secondary", "weapon_melee", "weapon_explosive", "weapon_special"}
			for i := 0; i < 5; i++ {
				if inv.GetItem(pairs[i]) != nil && *wFields[i] != pairs[i] {
					*wFields[i] = pairs[i]
					cols = append(cols, wCols[i])
					vals = append(vals, pairs[i])
				}
			}
			pFields := []*int{&e.PartHead, &e.PartFace, &e.PartJacket, &e.PartPocket, &e.PartGlove, &e.PartBelt, &e.PartHolster, &e.PartSkin}
			pCols := []string{"part_head", "part_face", "part_jacket", "part_pocket", "part_glove", "part_belt", "part_holster", "part_skin"}
			for i := 0; i < 8; i++ {
				v := realID(pairs[9+i])
				if *pFields[i] != v {
					*pFields[i] = v
					cols = append(cols, pCols[i])
					vals = append(vals, v)
				}
			}
			if e.BeretItem != pairs[17] {
				e.BeretItem = realID(pairs[17])
				cols = append(cols, "beret_item_part")
				vals = append(vals, e.BeretItem)
			}
			if len(cols) > 0 {
				shared.UpdateDB(c.Ctx(), c.Mgr.DB.Pool, "player_equipments", "owner_id", p.PlayerID, cols, vals)
			}
		}
		if changedItems {
			if len(items3) > 0 && items3[0] != 0 && e.DinoItem != items3[0] {
				e.DinoItem = realID(items3[0])
				shared.Update1(c.Ctx(), c.Mgr.DB.Pool, "player_equipments", "dino_item_chara", e.DinoItem, "owner_id", p.PlayerID)
			}
			if len(items3) > 1 && e.SprayID != items3[1] {
				e.SprayID = realID(items3[1])
				shared.Update1(c.Ctx(), c.Mgr.DB.Pool, "player_equipments", "spray_id", e.SprayID, "owner_id", p.PlayerID)
			}
			if len(items3) > 2 && e.NameCardID != items3[2] {
				e.NameCardID = realID(items3[2])
				shared.Update1(c.Ctx(), c.Mgr.DB.Pool, "player_equipments", "namecard_id", e.NameCardID, "owner_id", p.PlayerID)
			}
		}
		if changed6 {
			var cols []string
			var vals []any
			for i := 0; i < 6; i++ {
				v := 0
				if i < len(emo) && emo[i] != 0 {
					v = realID(emo[i])
				}
				if e.Emoticons[i] != v {
					e.Emoticons[i] = v
					cols = append(cols, fmt.Sprintf("emoticon_%d", i))
					vals = append(vals, v)
				}
			}
			if len(cols) > 0 {
				shared.UpdateDB(c.Ctx(), c.Mgr.DB.Pool, "player_equipments", "owner_id", p.PlayerID, cols, vals)
			}
		}
		var scCols []string
		var scVals []any
		if red := p.Character.GetCharacterSlot(slotsL[0]); red != nil && red.ID != e.CharaRedID {
			e.CharaRedID = realID(red.ID)
			scCols = append(scCols, "chara_red_side")
			scVals = append(scVals, e.CharaRedID)
		}
		if blue := p.Character.GetCharacterSlot(slotsL[1]); blue != nil && blue.ID != e.CharaBlueID {
			e.CharaBlueID = realID(blue.ID)
			scCols = append(scCols, "chara_blue_side")
			scVals = append(scVals, e.CharaBlueID)
		}
		if len(scCols) > 0 {
			shared.UpdateDB(c.Ctx(), c.Mgr.DB.Pool, "player_equipments", "owner_id", p.PlayerID, scCols, scVals)
		}
	}
	eqPtr := p.Equipment
	p.Mu.Unlock()

	if rm := roomOf(p); rm != nil {
		rm.Mu.Lock()
		if sl := rm.GetSlot(p.SlotID); sl != nil {
			sl.Equipment = eqPtr
		}
		rm.UpdateSlotsInfo()
		rm.Mu.Unlock()
	}
	c.Session.Send(ChangeEquipAck())
}
