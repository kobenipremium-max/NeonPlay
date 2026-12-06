package game

import (
	"context"
	"math/rand"
	"sync"
	"time"

	"github.com/jackc/pgx/v5/pgxpool"

	"pb-go/internal/shared"
)

const (
	RoomStateUNK         = 0
	RoomStateREADY       = 1
	RoomStateCOUNTDOWN   = 2
	RoomStateLOADING     = 3
	RoomStateRENDEZVOUS  = 4
	RoomStatePRE_BATTLE  = 5
	RoomStateBATTLE_READY = 6
	RoomStateBATTLE      = 7
	RoomStateBATTLE_END  = 8
	RoomStateEMPTY       = 9
)

const (
	SlotStateEMPTY       = 0
	SlotStateCLOSE       = 1
	SlotStateUNKNOWN     = 2
	SlotStateSHOP        = 3
	SlotStateINFO        = 4
	SlotStateCLAN        = 5
	SlotStateINVENTORY   = 6
	SlotStateGACHA       = 7
	SlotStateGIFTSHOP    = 8
	SlotStateNORMAL      = 9
	SlotStateREADY       = 10
	SlotStateLOAD        = 11
	SlotStateRENDEZVOUS  = 12
	SlotStatePRESTART    = 13
	SlotStateBATTLE_LOAD = 14
	SlotStateBATTLE_READY = 15
	SlotStateBATTLE      = 16
	SlotStatePLAYING     = 18
)

const (
	TeamALL  = -1
	TeamFR   = 0
	TeamCT   = 1
	TeamDRAW = 2
)

const (
	RoomCondDeathMatch   = 4
	RoomCondBomb         = 8
	RoomCondBattleRoyale = 11
	RoomCondDestroy      = 12
	RoomCondAnnihilation = 16
	RoomCondDefense      = 20
	RoomCondFreeForAll   = 24
	RoomCondBoss         = 28
	RoomCondAce          = 32
	RoomCondStepUp       = 36
	RoomCondTutorial     = 40
	RoomCondDomination   = 44
	RoomCondCrossCounter = 48
	RoomCondConvoy       = 52
	RoomCondRunaway      = 56
	RoomCondSeize        = 65
	RoomCondGlass        = 68
)

const (
	StageFlagTEAM_SWAP     = 1
	StageFlagRANDOM_MAP    = 2
	StageFlagPASSWORD      = 4
	StageFlagOBSERVER_MODE = 8
	StageFlagREAL_IP       = 16
	StageFlagTEAM_BALANCE  = 32
	StageFlagOBSERVER      = 64
	StageFlagINTER_ENTER   = 128
)

const (
	DeadAlive   = 1
	DeadDead    = 2
	DeadUseChat = 4
)

var (
	TIMES       = [11]int{3, 3, 3, 5, 7, 5, 10, 15, 20, 25, 30}
	KILLS       = [9]int{15, 30, 50, 60, 80, 100, 120, 140, 160}
	ROUNDS      = [6]int{1, 2, 3, 5, 7, 9}
	SWAP_ROUNDS = [6]int{1, 2, 2, 4, 6, 8}
)

const (
	KnuckleStage = 224
	BarefistID   = 323001
)

var idClassBit = map[int]int{3: 16, 4: 32, 5: 64, 6: 128, 10: 256, 16: 1024, 18: 32}
var basicPrimary = []int{105003, 106001, 103004, 104003}
var slotBits = [5]int{8, 4, 2, 1, 0}

func IDAllowed(itemID, flag int) bool {
	slotIdx := (itemID / 100000) - 1
	if slotIdx < 0 || slotIdx >= 5 {
		return false
	}
	if slotIdx != 4 && (flag&slotBits[slotIdx]) == 0 {
		return false
	}
	if slotIdx != 0 {
		return true
	}
	cls := (itemID / 1000) % 100
	if bit, ok := idClassBit[cls]; ok {
		return (flag & bit) != 0
	}
	return (flag & 0x1f0) == 0x1f0
}

func EnforceRoomWeapons(pairs [5]int, owned []int, flag, stage int) [5]int {
	if stage == KnuckleStage {
		return [5]int{0, 0, BarefistID, 0, pairs[4]}
	}
	if (flag & 0x1ff) == 0x1ff {
		return pairs
	}
	out := pairs
	for i := 0; i < 5; i++ {
		if out[i] == 0 || IDAllowed(out[i], flag) {
			continue
		}
		found := 0
		for _, o := range owned {
			if (o/100000) == i+1 && IDAllowed(o, flag) {
				found = o
				break
			}
		}
		if found != 0 {
			out[i] = found
			continue
		}
		if i == 0 {
			for _, b := range basicPrimary {
				if IDAllowed(b, flag) {
					found = b
					break
				}
			}
		}
		out[i] = found
	}
	return out
}

type MapMatch struct {
	ID    int
	Mode  int
	Limit int
	Tag   int
	Name  string
}

type MapRule struct {
	ID           int
	Rule         int
	StageOptions int
	Conditions   int
	Name         string
}

type MapStore struct {
	Mu      sync.RWMutex
	Matches []MapMatch
	Rules   []MapRule
}

func NewMapStore() *MapStore {
	return &MapStore{}
}

func (ms *MapStore) LoadMaps(ctx context.Context, pool *pgxpool.Pool) error {
	mRows, err := pool.Query(ctx, `SELECT map_id, mode_id, map_limit, tag, name FROM system_map_matches ORDER BY seq ASC`)
	if err != nil {
		return err
	}
	defer mRows.Close()
	var matches []MapMatch
	for mRows.Next() {
		var m MapMatch
		if err := mRows.Scan(&m.ID, &m.Mode, &m.Limit, &m.Tag, &m.Name); err != nil {
			return err
		}
		matches = append(matches, m)
	}
	if err := mRows.Err(); err != nil {
		return err
	}

	rRows, err := pool.Query(ctx, `SELECT mode_id, rule, stage_options, conditions, name FROM system_map_rules ORDER BY seq ASC`)
	if err != nil {
		return err
	}
	defer rRows.Close()
	var rules []MapRule
	for rRows.Next() {
		var r MapRule
		if err := rRows.Scan(&r.ID, &r.Rule, &r.StageOptions, &r.Conditions, &r.Name); err != nil {
			return err
		}
		rules = append(rules, r)
	}
	if err := rRows.Err(); err != nil {
		return err
	}

	ms.Mu.Lock()
	ms.Matches = matches
	ms.Rules = rules
	ms.Mu.Unlock()
	return nil
}

func (ms *MapStore) GetMapLimit(mapID, rule int) *MapMatch {
	ms.Mu.RLock()
	defer ms.Mu.RUnlock()
	for i := range ms.Matches {
		m := &ms.Matches[i]
		if m.ID != mapID {
			continue
		}
		for j := range ms.Rules {
			if ms.Rules[j].ID == m.Mode && ms.Rules[j].Rule == rule {
				cp := *m
				return &cp
			}
		}
	}
	return nil
}

func (ms *MapStore) PickRandomMap(randomMaps []byte, rule int) int {
	var ids []int
	totalBits := len(randomMaps) * 8
	for id := 0; id < totalBits; id++ {
		if ((randomMaps[id>>3] >> uint(id&7)) & 1) != 0 {
			if ms.GetMapLimit(id, rule) != nil {
				ids = append(ids, id)
			}
		}
	}
	if len(ids) == 0 {
		return -1
	}
	return ids[rand.Intn(len(ids))]
}

type SlotModel struct {
	ID                int
	Team              int
	State             int
	PlayerID          int64
	Equipment         *shared.PlayerEquipment
	DeathState        int
	FirstRespawn      bool
	Ping              int
	Latency           int
	FailLatencyTimes  int
	IsPlaying         int
	SpecGM            bool
	Stealth           bool
	ViewType          int
	Spectator         bool
	WithHost          bool
	Check             bool
	IsMercenary       bool
	MissionsCompleted bool
	Missions          *shared.PlayerMissions
	AILevel           int
	Score             int
	AllKills          int
	AllDeaths         int
	AllAssists        int
	AllHeadshots      int
	KillsOnLife       int
	LastKillState     int
	RepeatLastState   bool
	PassSequence      int
	SpawnsCount       int
	Objects           int
	EarnedEXP         int
	DamageBar1        int
	DamageBar2        int
	Exp               int
	Gold              int
	Cash              int
	SeasonPoint       int
	BonusSeasonPoint  int
	BonusFlags        int
	BonusCafeExp      int
	BonusItemExp      int
	BonusEventExp     int
	BonusCafePoint    int
	BonusItemPoint    int
	BonusEventPoint   int
	BonusBattlePass   int
	AR                [2]int
	SMG               [2]int
	SR                [2]int
	SG                [2]int
	MG                [2]int
	SHD               [2]int
	ItemUsages        []int
	StartTime         int64
	PreLoadDate       int64
	PreStartDate      int64
	Timing            *time.Timer
	DeathAt           int64
	RespawnTimer      *time.Timer
	Strikes           int
	GuardLogAt        int64
}

func NewSlotModel(id int) *SlotModel {
	return &SlotModel{
		ID:           id,
		Team:         id % 2,
		State:        SlotStateEMPTY,
		DeathState:   DeadAlive,
		FirstRespawn: true,
		Ping:         5,
	}
}

func (s *SlotModel) Flag() uint32 {
	return 1 << uint(s.ID)
}

func (s *SlotModel) ClientState() int {
	if s.State == 18 {
		return 18
	}
	if s.State == SlotStateBATTLE {
		if s.IsPlaying == 2 {
			return 19
		}
		return 16
	}
	if s.State >= 9 {
		return s.State + 3
	}
	return s.State
}

func (s *SlotModel) StopTiming() {
	if s.Timing != nil {
		s.Timing.Stop()
		s.Timing = nil
	}
}

func (s *SlotModel) ResetSlot() {
	s.StopTiming()
	s.DeathState = DeadAlive
	s.Ping = 5
	s.Latency = 0
	s.FailLatencyTimes = 0
	s.Score = 0
	s.AllKills = 0
	s.AllDeaths = 0
	s.AllAssists = 0
	s.AllHeadshots = 0
	s.KillsOnLife = 0
	s.LastKillState = 0
	s.PassSequence = 0
	s.SpawnsCount = 0
	s.Objects = 0
	s.EarnedEXP = 0
	s.DamageBar1 = 0
	s.DamageBar2 = 0
	s.Exp = 0
	s.Gold = 0
	s.Cash = 0
	s.SeasonPoint = 0
	s.BonusSeasonPoint = 0
	s.BonusFlags = 0
	s.BonusCafeExp = 0
	s.BonusItemExp = 0
	s.BonusEventExp = 0
	s.BonusCafePoint = 0
	s.BonusItemPoint = 0
	s.BonusEventPoint = 0
	s.BonusBattlePass = 0
	s.IsPlaying = 0
	s.AILevel = 0
	s.Check = false
	s.SpecGM = s.Stealth
	s.WithHost = false
	s.Spectator = false
	s.RepeatLastState = false
	s.MissionsCompleted = false
	s.FirstRespawn = true
	s.Missions = nil
	s.ItemUsages = nil
	if s.RespawnTimer != nil {
		s.RespawnTimer.Stop()
		s.RespawnTimer = nil
	}
	s.DeathAt = 0
	s.Strikes = 0
	s.AR = [2]int{}
	s.SMG = [2]int{}
	s.SR = [2]int{}
	s.SG = [2]int{}
	s.MG = [2]int{}
}

func (s *SlotModel) InBattleTime(nowMs int64) float64 {
	if s.StartTime == 0 {
		return 0
	}
	return float64(nowMs-s.StartTime) / 1000.0
}

type RoomServices interface {
	GetAccount(pid int64) *shared.Account
	Send(a *shared.Account, b []byte)
	UpdateStatus(a *shared.Account)
}

type RoomModel struct {
	Mu sync.Mutex

	RoomID           int
	Channel          *ChannelModel
	Svc              RoomServices
	Mgr              *Manager
	Slots            [18]*SlotModel
	ChannelID        int
	ChannelType      int
	ServerID         int
	Name             string
	Password         string
	MapName          string
	LeaderName       string
	MapID            int
	Rule             int
	Stage            int
	RoomType         int
	State            int
	Leader           int
	LeaderAddr       [4]byte
	Ping             int
	WeaponsFlag      int
	Flag             int
	NewInt           int
	KillTime         int
	Limit            int
	WatchRuleFlag    int
	BalanceType      int
	RandomMaps       [24]byte
	CountdownIG      int
	KillCam          int
	AICount          int
	AILevel          int
	AIType           int
	IngameAILevel    int
	CountPlayers     int
	CountMaxSlots    int
	Rounds           int
	TRex             int
	Seed             uint32
	UniqueRoomID     uint32
	FrKills          int
	FrDeaths         int
	FrAssists        int
	CtKills          int
	CtDeaths         int
	CtAssists        int
	FrRounds         int
	CtRounds         int
	FrDino           int
	CtDino           int
	SpawnsCount      int
	Bar1             int
	Bar2             int
	TimeRoom         int
	BattleStart      int64
	MatchStart       int64
	Actors           map[int64]bool
	StartTick        int64
	StartDate        uint32
	SwapRound        bool
	PreMatchCD       bool
	BlockedClan      bool
	ChangingSlots    bool
	Competitive      bool
	RoundEnding      bool
	ActiveC4         bool
	ClanMatch        *ClanMatchRef
	LastChangeTeam   int64
	LastPingSync     int64
	KickedPlayersHost map[int64]int64
	KickedPlayersVote []int64
	PingReports      map[int][]byte
	RequestRoomMaster []int64
	LastSeat         map[int64]int
	SlotRewards      *RoomSlotRewards

	CountdownTimer   *time.Timer
	CountdownEnd     int64
	PreMatchTimer    *time.Timer
	RoundTimer       *time.Timer
	BombTimer        *time.Timer
	BombEndAt        int64
	BombSite         int
	BombPos          [3]float32
	BombSlot         int
	BombSyncTicker   chan struct{}

	ActiveVote  *RoomVote
	Cooldowns   map[string]int64
	ChatRing    []ChatLine
	Reported    map[string]bool
	Destroyed   bool
}

type ClanMatchRef struct {
	Teams [2]*ClanTeam
}

type RoomSlotRewards struct {
	Slots [5]int
	Items [5]int
}

func NewRoomModel(roomID int, ch *ChannelModel, svc RoomServices, mgr *Manager) *RoomModel {
	nowMs := time.Now().UnixMilli()
	r := &RoomModel{
		RoomID:            roomID,
		Channel:           ch,
		Svc:               svc,
		Mgr:               mgr,
		ChannelID:         ch.ID,
		ChannelType:       ch.Type,
		ServerID:          ch.ServerID,
		State:             RoomStateREADY,
		Ping:              5,
		CountdownIG:       5,
		AICount:           1,
		AILevel:           8,
		Rounds:            1,
		TRex:              -1,
		UniqueRoomID:      uint32(((ch.ServerID & 0xff) << 20) | ((ch.ID & 0xff) << 12) | (roomID & 0xfff)),
		Actors:            make(map[int64]bool),
		LastChangeTeam:    nowMs,
		LastPingSync:      nowMs,
		KickedPlayersHost: make(map[int64]int64),
		PingReports:       make(map[int][]byte),
		LastSeat:          make(map[int64]int),
		Cooldowns:         make(map[string]int64),
		Reported:          make(map[string]bool),
	}
	for i := 0; i < 18; i++ {
		r.Slots[i] = NewSlotModel(i)
	}
	return r
}

func (r *RoomModel) GenerateSeed() {
	r.Seed = uint32(((r.MapID & 0xff) << 20) | ((r.Rule & 0xff) << 12) | (r.RoomType & 0xfff))
}

func (r *RoomModel) GetFlag() int {
	f := 0
	if (r.Flag & StageFlagTEAM_SWAP) != 0 {
		f += 1
	}
	if (r.Flag & StageFlagRANDOM_MAP) != 0 {
		f += 2
	}
	if (r.Flag&StageFlagPASSWORD) != 0 || len(r.Password) > 0 {
		f += 4
	}
	if (r.Flag & StageFlagOBSERVER_MODE) != 0 {
		f += 8
	}
	if (r.Flag & StageFlagREAL_IP) != 0 {
		f += 16
	}
	if (r.Flag & StageFlagOBSERVER) != 0 {
		f += 64
	}
	if (r.Flag&StageFlagINTER_ENTER) != 0 || (r.Limit > 0 && r.State > RoomStateREADY) {
		f += 128
	}
	r.Flag = f
	return f
}

func (r *RoomModel) IsBotMode() bool {
	return r.Stage == 2 || r.Stage == 4 || r.Stage == 6
}

func (r *RoomModel) IsDinoMode(t string) bool {
	if t == "DE" {
		return r.RoomType == RoomCondBoss
	}
	if t == "CC" {
		return r.RoomType == RoomCondCrossCounter
	}
	return r.RoomType == RoomCondBoss || r.RoomType == RoomCondCrossCounter
}

func (r *RoomModel) IsPreparing() bool {
	return r.State >= RoomStateLOADING
}

func (r *RoomModel) IsStartingMatch() bool {
	return r.State > RoomStateREADY
}

func (r *RoomModel) ThisModeHaveCD() bool {
	t := r.RoomType
	return t == RoomCondBomb || t == RoomCondAnnihilation || t == RoomCondBoss || t == RoomCondCrossCounter || t == RoomCondConvoy || t == RoomCondAce
}

func (r *RoomModel) ThisModeHaveRounds() bool {
	t := r.RoomType
	return t == RoomCondBomb || t == RoomCondDestroy || t == RoomCondAnnihilation || t == RoomCondDefense || t == RoomCondConvoy || t == RoomCondAce
}

func (r *RoomModel) IsTeamSwap() bool {
	return (r.Flag & StageFlagTEAM_SWAP) != 0
}

func (r *RoomModel) ValidateTeam(team, costume int) int {
	if r.RoomType == RoomCondFreeForAll {
		return costume
	}
	if r.SwapRound && r.IsTeamSwap() {
		if team == 0 {
			return 1
		}
		return 0
	}
	return team
}

func (r *RoomModel) SetSlotCount(count int, isCreate, isUpdate bool) {
	if r.Mgr == nil || r.Mgr.Maps == nil {
		return
	}
	ml := r.Mgr.Maps.GetMapLimit(r.MapID, r.Rule)
	if ml == nil {
		return
	}
	if count > ml.Limit {
		count = ml.Limit
	}
	if r.RoomType == RoomCondTutorial {
		count = 1
	}
	if r.IsBotMode() {
		count = 8
	}
	if count <= 0 {
		count = 1
	}
	if isCreate {
		for _, s := range r.Slots {
			if s.ID >= count && s.ID != 16 && s.ID != 17 {
				s.State = SlotStateCLOSE
			}
		}
	} else if isUpdate && !r.IsBotMode() {
		for _, s := range r.Slots {
			if s.ID >= 16 {
				continue
			}
			if s.ID >= count && s.State == SlotStateEMPTY && s.PlayerID == 0 {
				s.State = SlotStateCLOSE
			} else if s.ID < count && s.State == SlotStateCLOSE {
				s.State = SlotStateEMPTY
			}
		}
	}
	if isUpdate {
		r.UpdateSlotsInfo()
	}
}

func (r *RoomModel) GetSlotCount() int {
	n := 0
	for _, s := range r.Slots {
		if s.ID < 16 && s.State != SlotStateCLOSE {
			n++
		}
	}
	return n
}

func (r *RoomModel) GetSlot(i int) *SlotModel {
	if i >= 0 && i < 18 {
		return r.Slots[i]
	}
	return nil
}

func (r *RoomModel) GetCountPlayers() int {
	n := 0
	for _, s := range r.Slots {
		if s.PlayerID > 0 {
			a := r.Svc.GetAccount(s.PlayerID)
			if a != nil && a.SlotID != -1 {
				n++
			}
		}
	}
	return n
}

func (r *RoomModel) GetVisiblePlayers() int {
	n := 0
	for _, s := range r.Slots {
		if s.PlayerID > 0 && !s.Stealth {
			a := r.Svc.GetAccount(s.PlayerID)
			if a != nil && a.SlotID != -1 {
				n++
			}
		}
	}
	return n
}

func (r *RoomModel) GetAllPlayers(state, typ int, exc ...int) []*shared.Account {
	var out []*shared.Account
	for _, s := range r.Slots {
		if s.PlayerID <= 0 {
			continue
		}
		skip := false
		for _, e := range exc {
			if s.ID == e {
				skip = true
				break
			}
		}
		if skip {
			continue
		}
		if state >= 0 {
			if typ == 0 && s.State != state {
				continue
			}
			if typ != 0 && s.State <= state {
				continue
			}
		}
		a := r.Svc.GetAccount(s.PlayerID)
		if a != nil && a.SlotID != -1 {
			out = append(out, a)
		}
	}
	return out
}

func (r *RoomModel) GetAllPlayersExceptPid(pid int64) []*shared.Account {
	var out []*shared.Account
	for _, a := range r.GetAllPlayers(-1, 0) {
		if a.PlayerID != pid {
			out = append(out, a)
		}
	}
	return out
}

func (r *RoomModel) GetPlayingPlayers(team, state, typ, exc int) int {
	n := 0
	for _, s := range r.Slots {
		if s.PlayerID <= 0 || s.ID == exc || s.SpecGM {
			continue
		}
		if typ == 0 && s.State != state {
			continue
		}
		if typ != 0 && s.State <= state {
			continue
		}
		if team != TeamDRAW && s.Team != team {
			continue
		}
		a := r.Svc.GetAccount(s.PlayerID)
		if a != nil && a.SlotID != -1 {
			n++
		}
	}
	return n
}

func (r *RoomModel) GetReadyPlayers() int {
	n := 0
	for _, s := range r.Slots {
		if s.State < SlotStateREADY || s.Equipment == nil {
			continue
		}
		a := r.Svc.GetAccount(s.PlayerID)
		if a != nil && a.SlotID == s.ID {
			n++
		}
	}
	return n
}

func (r *RoomModel) GetLeader() *shared.Account {
	if len(r.GetAllPlayers(-1, 0)) <= 0 {
		return nil
	}
	if r.Leader == -1 {
		r.SetNewLeader(-1, SlotStateEMPTY, -1, false)
	}
	if r.Leader == -1 {
		return nil
	}
	return r.Svc.GetAccount(r.Slots[r.Leader].PlayerID)
}

func (r *RoomModel) SetNewLeader(slot, floor, old int, update bool) {
	if slot != -1 {
		r.Leader = slot
	} else {
		for _, x := range r.Slots {
			if x.ID != old && x.PlayerID > 0 && x.State > floor && !x.SpecGM {
				r.Leader = x.ID
				break
			}
		}
	}
	if r.Leader != -1 && r.Slots[r.Leader].State == SlotStateREADY {
		r.Slots[r.Leader].State = SlotStateNORMAL
	}
	if update {
		r.UpdateSlotsInfo()
	}
}

func (r *RoomModel) ChangeSlotState(slotIdx, st int, send bool) {
	s := r.GetSlot(slotIdx)
	if s == nil || s.State == st {
		return
	}
	s.State = st
	if st == SlotStateEMPTY || st == SlotStateCLOSE {
		s.PlayerID = 0
	}
	if send {
		r.UpdateSlotsInfo()
	}
}

func (r *RoomModel) AddPlayer(p *shared.Account, team int) int {
	free := func(x *SlotModel) bool {
		return x.ID < 16 && x.PlayerID == 0 && x.State == SlotStateEMPTY
	}
	var picked *SlotModel
	if was, ok := r.LastSeat[p.PlayerID]; ok {
		delete(r.LastSeat, p.PlayerID)
		if r.State >= RoomStateLOADING {
			if was >= 0 && was < 16 && free(r.Slots[was]) {
				picked = r.Slots[was]
			} else {
				for _, x := range r.Slots {
					if free(x) && x.Team == was%2 {
						picked = x
						break
					}
				}
			}
		}
	}
	if picked == nil {
		for _, x := range r.Slots {
			if free(x) && (team < 0 || x.Team == team) {
				picked = x
				break
			}
		}
	}
	if picked == nil {
		return -1
	}
	picked.PlayerID = p.PlayerID
	picked.State = SlotStateNORMAL
	p.Room = r
	p.SlotID = picked.ID
	picked.Equipment = p.Equipment
	p.Status.RoomID = uint8(r.RoomID & 0xff)
	r.Svc.UpdateStatus(p)
	r.Channel.RemoveFromLobby(p)
	return picked.ID
}

func (r *RoomModel) AddStealthPlayer(p *shared.Account) int {
	var picked *SlotModel
	for _, x := range r.Slots {
		if x.ID >= 16 && x.PlayerID == 0 && x.State == SlotStateEMPTY {
			picked = x
			break
		}
	}
	if picked == nil {
		return -1
	}
	picked.PlayerID = p.PlayerID
	picked.State = SlotStateNORMAL
	picked.SpecGM = true
	picked.Stealth = true
	picked.ViewType = 2
	p.Room = r
	p.SlotID = picked.ID
	picked.Equipment = p.Equipment
	p.Status.RoomID = uint8(r.RoomID & 0xff)
	r.Svc.UpdateStatus(p)
	r.Channel.RemoveFromLobby(p)
	return picked.ID
}

func (r *RoomModel) MaySignal(role string, slot int, playerID int64) bool {
	if r.State < RoomStateLOADING || r.State > RoomStateBATTLE_END {
		return false
	}
	s := r.GetSlot(slot)
	if s == nil || s.PlayerID <= 0 || s.PlayerID != playerID || s.State < SlotStateLOAD {
		return false
	}
	a := r.Svc.GetAccount(s.PlayerID)
	if a == nil || a.Room != r || a.SlotID != slot {
		return false
	}
	return role == "guest" || r.Leader == slot
}

func (r *RoomModel) SendToPlayers(b []byte, list []*shared.Account) {
	if len(b) == 0 {
		return
	}
	for _, a := range list {
		r.Svc.Send(a, b)
	}
}

func (r *RoomModel) UpdateSlotsInfo() {
	all := r.GetAllPlayers(-1, 0)
	hasStealth := false
	for _, s := range r.Slots {
		if s.Stealth {
			hasStealth = true
			break
		}
	}
	if !hasStealth {
		r.SendToPlayers(SlotInfoAck(r, false), all)
		return
	}
	var gmList, normList []*shared.Account
	for _, a := range all {
		if a.IsGM() {
			gmList = append(gmList, a)
		} else {
			normList = append(normList, a)
		}
	}
	if len(gmList) > 0 {
		r.SendToPlayers(SlotInfoAck(r, false), gmList)
	}
	if len(normList) > 0 {
		r.SendToPlayers(SlotInfoAck(r, true), normList)
	}
}

func (r *RoomModel) SendAboutSlot(slotID int, b []byte, list []*shared.Account) {
	if s := r.GetSlot(slotID); s != nil && s.Stealth {
		var gmList []*shared.Account
		for _, a := range list {
			if a.IsGM() {
				gmList = append(gmList, a)
			}
		}
		r.SendToPlayers(b, gmList)
		return
	}
	r.SendToPlayers(b, list)
}

func (r *RoomModel) UpdateRoomInfo() {
	r.GenerateSeed()
	r.SendToPlayers(ChangeRoomInfoAck(r), r.GetAllPlayers(-1, 0))
}

func (r *RoomModel) GetInBattleTime() int {
	if r.BattleStart == 0 || (r.State != RoomStateBATTLE && r.State != RoomStatePRE_BATTLE) {
		return 0
	}
	sec := int((time.Now().UnixMilli() - r.BattleStart) / 1000)
	if sec < 0 {
		return 0
	}
	return sec
}

func (r *RoomModel) GetInBattleTimeLeft() int {
	idx := (r.KillTime >> 4) & 15
	mins := 10
	if idx >= 0 && idx < len(TIMES) {
		mins = TIMES[idx]
	}
	return mins*60 - r.GetInBattleTime()
}

func (r *RoomModel) CountdownTimeLeft() int {
	if r.CountdownTimer == nil {
		return 0
	}
	sec := int((r.CountdownEnd - time.Now().UnixMilli()) / 1000)
	if sec < 0 {
		return 0
	}
	return sec
}

func (r *RoomModel) GetSlotsFlag(noSpectators, missions bool) uint32 {
	var f uint32
	for _, s := range r.Slots {
		if s.State < SlotStateLOAD {
			continue
		}
		if noSpectators && s.Spectator {
			continue
		}
		if missions && !s.MissionsCompleted {
			continue
		}
		f += s.Flag()
	}
	return f
}

func (r *RoomModel) StopBomb() {
	if r.BombTimer != nil {
		r.BombTimer.Stop()
		r.BombTimer = nil
	}
	if r.BombSyncTicker != nil {
		close(r.BombSyncTicker)
		r.BombSyncTicker = nil
	}
	r.ActiveC4 = false
}

func (r *RoomModel) StopTimers() {
	if r.CountdownTimer != nil {
		r.CountdownTimer.Stop()
		r.CountdownTimer = nil
	}
	if r.PreMatchTimer != nil {
		r.PreMatchTimer.Stop()
		r.PreMatchTimer = nil
	}
	if r.RoundTimer != nil {
		r.RoundTimer.Stop()
		r.RoundTimer = nil
	}
	r.StopBomb()
}

func (r *RoomModel) RunBattleEndHooks() {
	r.ChatRing = nil
	r.ActiveVote = nil
	r.Cooldowns = make(map[string]int64)
	r.PingReports = make(map[int][]byte)
	r.Reported = make(map[string]bool)
}

func (r *RoomModel) RunSlotLeftHooks(slotID int) {
	if v := r.ActiveVote; v != nil && (slotID == v.Creator || slotID == v.Victim) && r.State == RoomStateBATTLE {
		cancelVoteLocked(r)
	}
}
