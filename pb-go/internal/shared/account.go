package shared

import (
	"sync"
	"time"
)

const (
	AccessBanned     = -1
	AccessNormal     = 0
	AccessVIP        = 2
	AccessModerator  = 50
	AccessGameMaster = 100
)

func IsDefinedAccess(v int) bool {
	return v == AccessBanned || v == AccessNormal || v == AccessVIP || v == AccessModerator || v == AccessGameMaster
}

// AccountStatus encodes u32 [channel, room, server, clanMatch].
type AccountStatus struct {
	ChannelID   uint8
	RoomID      uint8
	ServerID    uint8
	ClanMatchID uint8
}

func (s *AccountStatus) Buffer() uint32 {
	return uint32(s.ChannelID) | (uint32(s.RoomID) << 8) | (uint32(s.ServerID) << 16) | (uint32(s.ClanMatchID) << 24)
}

func (s *AccountStatus) SetData(v uint32) {
	s.ChannelID = uint8(v & 0xff)
	s.RoomID = uint8((v >> 8) & 0xff)
	s.ServerID = uint8((v >> 16) & 0xff)
	s.ClanMatchID = uint8((v >> 24) & 0xff)
}

func (s *AccountStatus) Reset() bool {
	before := s.Buffer()
	s.SetData(0xffffffff)
	return before != 0xffffffff
}

type ClanModel struct {
	ID        int
	Rank      int
	Exp       int
	Name      string
	OwnerID   int64
	Logo      uint32
	NameColor int
	Effect    int
	Unit      int
}

func DefaultClanModel() ClanModel {
	return ClanModel{Logo: 0xffffffff}
}

type Account struct {
	Mu sync.Mutex

	PlayerID       int64
	Username       string
	Password       string
	Email          string
	Age            int
	Nickname       string
	NickColor      int
	Rank           int
	Exp            int
	Gold           int
	Cash           int
	CafePC         int
	Access         int
	IsOnline       bool
	ClanID         int
	ClanAccess     int
	ClanDate       uint32
	Effects        uint64
	LastRankUpDate uint32
	BanObjectID    int64
	Ribbon         int
	Ensign         int
	Medal          int
	MasterMedal    int
	Tags           int
	InventoryPlus  int
	CountryFlags   int
	IP4Address     string
	MacAddress     string
	Token          string
	Status         AccountStatus

	// Game-side runtime state
	ServerID              int
	ChannelID             int
	SlotID                int
	Room                  any
	SessionID             uint32
	Connection            any
	LastRoomPage          int
	LastPlayerPage        int
	MissionCardBootstrap  int
	LoadedShop            bool
	ShopCatalogVer        int32
	FindClanID            int
	FindPlayer            string
	Clan                  ClanModel
	HideGMColor           bool
	AntiKickGM            bool
	RefreshLobbyInfo      bool
	UpdateSeasonpass      bool
	Last                  map[string]time.Time
	CreatedAt             time.Time
	LastLoginDate         time.Time
	AuthSide              bool
	IsBotSim              bool

	Config      *PlayerConfig
	MyConfigsLoaded bool
	Bonus       *PlayerBonus
	Event       *PlayerEvent
	Title       *PlayerTitles
	Inventory   *PlayerInventory
	Statistic   *PlayerStatistic
	Character   *PlayerCharacters
	Equipment   *PlayerEquipment
	Friends     []FriendModel
	Quickjoins  []QuickstartModel
	Mission     *PlayerMissions
	Report      *PlayerReport
	Battlepass  *PlayerBattlepass
	Competitive *PlayerCompetitive
}

func NewAccount(now time.Time) *Account {
	if now.IsZero() {
		now = time.Now().UTC()
	}
	return &Account{
		ServerID:      -1,
		ChannelID:     -1,
		SlotID:        -1,
		Clan:          DefaultClanModel(),
		Last:          make(map[string]time.Time),
		CreatedAt:     now,
		LastLoginDate: now,
		Config:        NewPlayerConfig(),
		Bonus:         NewPlayerBonus(),
		Event:         &PlayerEvent{},
		Title:         NewPlayerTitles(),
		Inventory:     &PlayerInventory{},
		Statistic:     &PlayerStatistic{},
		Character:     &PlayerCharacters{},
		Equipment:     NewPlayerEquipment(),
		Mission:       NewPlayerMissions(),
		Report:        &PlayerReport{},
		Battlepass:    &PlayerBattlepass{},
		Competitive:   &PlayerCompetitive{},
	}
}

func (a *Account) LastAt(k string) time.Time {
	if t, ok := a.Last[k]; ok {
		return t
	}
	return a.CreatedAt
}

func (a *Account) Touch(k string, now time.Time) {
	if a.Last == nil {
		a.Last = make(map[string]time.Time)
	}
	a.Last[k] = now
}

func (a *Account) DurationSince(k string, now time.Time) float64 {
	return now.Sub(a.LastAt(k)).Seconds()
}

func (a *Account) GetRank() int {
	fake := NoFakeRank
	if a.Bonus != nil {
		fake = a.Bonus.FakeRank
	}
	return ResolveRank(a.Rank, fake)
}

func (a *Account) GetDisplayRank() int {
	return a.GetRank()
}

func (a *Account) AuthLevel() int {
	if a.Access == AccessBanned {
		return AccessBanned
	}
	if a.Access >= AccessGameMaster {
		return AccessGameMaster
	}
	if a.Access >= AccessModerator {
		return AccessModerator
	}
	switch a.Rank {
	case 53:
		if a.AuthSide {
			return AccessNormal
		}
		return AccessGameMaster
	case 54:
		if a.AuthSide {
			return AccessNormal
		}
		return AccessModerator
	case 58:
		return AccessGameMaster
	case 59:
		return AccessModerator
	default:
		return AccessNormal
	}
}

func (a *Account) IsGM() bool {
	return a.AuthLevel() > AccessNormal
}

func (a *Account) UseChatGM(hideGMColor bool) bool {
	if hideGMColor {
		return false
	}
	return a.Rank == 53 || a.Rank == 54 || a.Rank == 58 || a.Rank == 59 || IsStaffRank(a.Rank)
}

func (a *Account) NextCharaSlot() int {
	used := make(map[int]bool, len(a.Character.Characters))
	for _, c := range a.Character.Characters {
		used[c.Slot] = true
	}
	s := 0
	for used[s] {
		s++
	}
	return s
}
