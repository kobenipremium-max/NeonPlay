package shared

const (
	MissionSlots        = 4
	MissionProgressSize = 40
)

type PlayerEquipment struct {
	WeaponPrimary   int
	WeaponSecondary int
	WeaponMelee     int
	WeaponExplosive int
	WeaponSpecial   int
	CharaRedID      int
	CharaBlueID     int
	PartHead        int
	PartFace        int
	PartJacket      int
	PartPocket      int
	PartGlove       int
	PartBelt        int
	PartHolster     int
	PartSkin        int
	DinoItem        int
	BeretItem       int
	AccessoryID     int
	SprayID         int
	NameCardID      int
	Emoticons       [6]int
}

func NewPlayerEquipment() *PlayerEquipment {
	return &PlayerEquipment{
		WeaponPrimary:   103004,
		WeaponSecondary: 202022,
		WeaponMelee:     301012,
		WeaponExplosive: 407001,
		WeaponSpecial:   508002,
		CharaRedID:      601001,
		CharaBlueID:     602002,
		DinoItem:        1500511,
	}
}

type PlayerBonus struct {
	Bonuses         int
	CrosshairColor  int
	FreePass        int
	FakeRank        int
	FakeNick        string
	MuzzleColor     int
	NickBorderColor int
}

func NewPlayerBonus() *PlayerBonus {
	return &PlayerBonus{
		CrosshairColor: 4,
		FakeRank:       NoFakeRank,
	}
}

type PlayerConfig struct {
	Config           int
	ShowBlood        int
	Crosshair        int
	HandPosition     int
	AudioSFX         int
	AudioBGM         int
	AudioEnable      int
	Sensitivity      int
	PointOfView      int
	InvertMouse      int
	EnableInviteMsg  int
	EnableWhisperMsg int
	Macro            int
	Macro1           string
	Macro2           string
	Macro3           string
	Macro4           string
	Macro5           string
	Nations          int
	KeyboardKeys     [240]byte
}

func NewPlayerConfig() *PlayerConfig {
	return &PlayerConfig{
		Config:      55,
		ShowBlood:   11,
		Crosshair:   2,
		AudioSFX:    100,
		AudioBGM:    60,
		AudioEnable: 7,
		Sensitivity: 50,
		PointOfView: 80,
		Macro:       31,
	}
}

type PlayerEvent struct {
	LastVisitCheckDay       int
	LastVisitSeqType        int
	LastVisitDate           uint32
	LastXmasDate            uint32
	LastPlaytimeDate        uint32
	LastPlaytimeValue       int
	LastPlaytimeFinish      int
	LastLoginDate           uint32
	LastQuestDate           uint32
	LastQuestFinish         int
	CurrentPlaytimeEventID  int
	PlaytimeCompletedLevels string
	LastVisitRewardDay      int
}

type PlayerTitles struct {
	Equiped1 int
	Equiped2 int
	Equiped3 int
	Flags    uint64
	Slots    int
}

func NewPlayerTitles() *PlayerTitles {
	return &PlayerTitles{Slots: 1}
}

type QuickstartModel struct {
	MapID        int
	Rule         int
	StageOptions int
	Type         int
}

type PlayerBattlepass struct {
	BattlepassID           int
	BattlepassPremiumLevel int
	BattlepassNormalLevel  int
	HavePremium            bool
	EarnedPoints           int
	DailyPoints            int
	LastRecord             uint32
}

type PlayerCompetitive struct {
	Level  int
	Points int
}

type PlayerReport struct {
	TicketCount   int
	ReportedCount int
}

type MissionSlot struct {
	CardSetID   int
	CurrentCard int
	Progress    [MissionProgressSize]byte
}

func (m *MissionSlot) IsEmpty() bool {
	return m.CardSetID == 0
}

func (m *MissionSlot) Clone() *MissionSlot {
	cp := *m
	return &cp
}

type PlayerMissions struct {
	ActualMission int
	SelectedCard  bool
	Slots         [MissionSlots]*MissionSlot
}

func NewPlayerMissions() *PlayerMissions {
	pm := &PlayerMissions{}
	for i := 0; i < MissionSlots; i++ {
		pm.Slots[i] = &MissionSlot{}
	}
	return pm
}

func (pm *PlayerMissions) At(i int) *MissionSlot {
	if i < 0 || i >= MissionSlots {
		return pm.Slots[0]
	}
	return pm.Slots[i]
}

func (pm *PlayerMissions) Current() *MissionSlot {
	return pm.At(pm.ActualMission)
}

func (pm *PlayerMissions) OwnsCardSet(id int) bool {
	if id <= 0 {
		return false
	}
	for _, s := range pm.Slots {
		if s.CardSetID == id {
			return true
		}
	}
	return false
}

func (pm *PlayerMissions) FindFreeSlot() int {
	for i, s := range pm.Slots {
		if s.IsEmpty() {
			return i
		}
	}
	return -1
}

func (pm *PlayerMissions) FirstOwnedSlot() int {
	for i, s := range pm.Slots {
		if !s.IsEmpty() {
			return i
		}
	}
	return 0
}

func (pm *PlayerMissions) Clone() *PlayerMissions {
	cp := &PlayerMissions{
		ActualMission: pm.ActualMission,
		SelectedCard:  pm.SelectedCard,
	}
	for i := 0; i < MissionSlots; i++ {
		cp.Slots[i] = pm.Slots[i].Clone()
	}
	return cp
}

type CharacterModel struct {
	ObjectID   int64
	ID         int
	Slot       int
	Name       string
	CreateDate uint32
	PlayTime   uint32
}

type PlayerCharacters struct {
	Characters []*CharacterModel
}

func (pc *PlayerCharacters) GetCharacter(id int) *CharacterModel {
	for _, c := range pc.Characters {
		if c.ID == id {
			return c
		}
	}
	return nil
}

func (pc *PlayerCharacters) GetCharacterSlot(slot int) *CharacterModel {
	for _, c := range pc.Characters {
		if c.Slot == slot {
			return c
		}
	}
	return nil
}

type PlayerInventory struct {
	Items []*ItemsModel
}

func (pi *PlayerInventory) GetItem(id int) *ItemsModel {
	for _, it := range pi.Items {
		if it.ID == id {
			return it
		}
	}
	return nil
}

func (pi *PlayerInventory) GetItemByObject(objectID int64) *ItemsModel {
	for _, it := range pi.Items {
		if it.ObjectID == objectID {
			return it
		}
	}
	return nil
}

type FriendModel struct {
	PlayerID int64
	ObjectID int64
	State    int
	Removed  bool
}

type Stat map[string]int

type StatKind string

const (
	StatBasic     StatKind = "basic"
	StatSeason    StatKind = "season"
	StatClan      StatKind = "clan"
	StatDaily     StatKind = "daily"
	StatWeapon    StatKind = "weapon"
	StatAcemode   StatKind = "acemode"
	StatBattlecup StatKind = "battlecup"
	StatMercenary StatKind = "mercenary"
)

var StatFields = map[StatKind][]string{
	StatBasic:     {"matches", "matchWins", "matchLoses", "matchDraws", "killsCount", "deathsCount", "headshotsCount", "assistsCount", "escapesCount", "mvpCount", "totalMatchesCount", "totalKillsCount"},
	StatSeason:    {"matches", "matchWins", "matchLoses", "matchDraws", "killsCount", "deathsCount", "headshotsCount", "assistsCount", "escapesCount", "mvpCount", "totalMatchesCount", "totalKillsCount"},
	StatClan:      {"matches", "matchWins", "matchLoses"},
	StatDaily:     {"matches", "matchWins", "matchLoses", "matchDraws", "killsCount", "deathsCount", "headshotsCount", "expGained", "pointGained", "playtime"},
	StatWeapon:    {"assaultKills", "assaultDeaths", "smgKills", "smgDeaths", "sniperKills", "sniperDeaths", "machinegunKills", "machinegunDeaths", "shotgunKills", "shotgunDeaths", "shieldKills", "shieldDeaths"},
	StatAcemode:   {"matches", "matchWins", "matchLoses", "kills", "deaths", "headshots", "assists", "escapes", "winstreaks"},
	StatBattlecup: {"matches", "matchWins", "matchLoses", "killsCount", "deathsCount", "headshotsCount", "assistsCount", "escapesCount", "averageDamage", "playTime"},
	StatMercenary: {"matches", "matchWins", "matchLoses", "dropsCount", "killsCount", "deathsCount", "headshotsCount", "assistsCount"},
}

func NewStat(k StatKind) Stat {
	m := make(Stat)
	for _, f := range StatFields[k] {
		m[f] = 0
	}
	return m
}

type PlayerStatistic struct {
	Basic     Stat
	Season    Stat
	Clan      Stat
	Daily     Stat
	Weapon    Stat
	Acemode   Stat
	Battlecup Stat
	Mercenary Stat
}

func (ps *PlayerStatistic) ByKind(k StatKind) Stat {
	switch k {
	case StatBasic:
		return ps.Basic
	case StatSeason:
		return ps.Season
	case StatClan:
		return ps.Clan
	case StatDaily:
		return ps.Daily
	case StatWeapon:
		return ps.Weapon
	case StatAcemode:
		return ps.Acemode
	case StatBattlecup:
		return ps.Battlecup
	case StatMercenary:
		return ps.Mercenary
	default:
		return nil
	}
}

func (ps *PlayerStatistic) SetByKind(k StatKind, s Stat) {
	switch k {
	case StatBasic:
		ps.Basic = s
	case StatSeason:
		ps.Season = s
	case StatClan:
		ps.Clan = s
	case StatDaily:
		ps.Daily = s
	case StatWeapon:
		ps.Weapon = s
	case StatAcemode:
		ps.Acemode = s
	case StatBattlecup:
		ps.Battlecup = s
	case StatMercenary:
		ps.Mercenary = s
	}
}

func BCWinRatio(b Stat) int {
	if b == nil {
		return 0
	}
	if b["matchWins"] <= 0 && b["matches"] <= 0 {
		return 0
	}
	denom := float64(b["matchWins"] + b["matchLoses"])
	return int(CSFloorInt((float64(b["matchWins"]*100) + 0.5) / denom))
}

func BCKDRatio(b Stat) int {
	if b == nil {
		return 0
	}
	if b["headshotsCount"] <= 0 && b["killsCount"] <= 0 {
		return 0
	}
	denom := float64(b["killsCount"] + b["deathsCount"])
	return int(CSFloorInt((float64(b["killsCount"]*100) + 0.5) / denom))
}
