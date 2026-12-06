package core

import (
	"pb-go/internal/proto/matchudp"
)

const (
	BarefistID = 323001

	partRateMax       = 1.2
	webPartRateMax    = 1.3 // maximum human body rate in the Cross character table
	damageUpMax       = 0.1
	headDamageMax     = 255
	fireSpeedTitleMax = 0.01
	fireDelayMin      = 0.06
	fireRateSlack     = 0.15
	fireWindowMs      = 1000
	strikeWindowMs    = 60000
	warnEveryMs       = 5000
)

const (
	hitPartUNK  = 0
	hitPartALL  = 1
	hitPartHEAD = 14

	deathUNK             = 0
	deathDEFAULT         = 1
	deathBOOM            = 2
	deathHEADSHOT        = 3
	deathFALLING         = 4
	deathOBJECTEXPLOSION = 5
	deathFASTOBJECT      = 6
	deathPOISON          = 7
	deathTRAMPLED        = 8
	deathHOWL            = 9
	deathMEDICALKIT      = 10

	hitTypeNormal             = 0
	hitTypeHeadshotCritical   = 1
	hitTypeHeadshotProtection = 2
	hitTypeHelmetProtection   = 3
	hitTypeWebFinalDamage     = 4

	objTypeNothing    = 0
	objTypeUser       = 1
	objTypeUserObject = 2
	objTypeObject     = 3

	roomCondDeathMatch = 4
	roomCondBomb       = 8
	roomCondDestroy    = 12
	roomCondDefense    = 20
	roomCondBoss       = 28

	mapRuleHeadHunter = 32
	mapRuleChaos      = 80

	classDino = 19

	teamFR   = 0
	teamCT   = 1
	teamDRAW = 2
)

const (
	wsPrimary   = 0
	wsSecondary = 16
	wsMelee     = 32
	wsExplosive = 48
	wsSpecial   = 64
	wsMission   = 80
	wsDual      = 128
	wsExt       = 144

	actionUnk2048 = 2048
	actionUnk4096 = 4096

	heliInMove  = 16
	heliStopped = 128

	bombFlagStart  = 1
	bombFlagStop   = 2
	bombFlagDefuse = 4
)

var reliableEventsMask uint32 = matchudp.EvHitData | matchudp.EvGrenadeHit | matchudp.EvSuicide |
	matchudp.EvDropWeapon | matchudp.EvGetWeaponForClient | matchudp.EvRadioChat | matchudp.EvMissionData |
	matchudp.EvUseObject | matchudp.EvCharaFireNHitData | matchudp.EvGetWeaponForHost |
	matchudp.EvFireDataOnObject | matchudp.EvFireNHitDataOnObject | matchudp.EvSeizeDataForClient | matchudp.EvWeaponSync

type MatchConfig struct {
	UDPVersion       string
	AntiScript       bool
	CheckLoadout     bool
	FireRateCap      bool
	StrikeLimit      int
	UseMaxAmmoInDrop bool
	MaxDropWpnCount  int
	UseHitMarker     bool
	SendPingSync     bool
	SendFailMsg      bool
	PlantDuration    float64
	DefuseDuration   float64
	BarefistOnly     bool
}

func DefaultConfig() MatchConfig {
	return MatchConfig{
		UDPVersion:       "-31247.1733",
		AntiScript:       true,
		CheckLoadout:     true,
		FireRateCap:      true,
		StrikeLimit:      30,
		UseMaxAmmoInDrop: false,
		MaxDropWpnCount:  25,
		UseHitMarker:     false,
		SendPingSync:     true,
		SendFailMsg:      true,
		PlantDuration:    5,
		DefuseDuration:   7,
	}
}

type Half3 struct {
	X, Y, Z uint16
}

type AnimModel struct {
	ID        int
	Duration  float64
	NextAnim  int
	OtherObj  int
	OtherAnim int
}

type ObjectModel struct {
	ID          int
	Life        int
	Animation   int
	UltraSync   int
	UpdateID    int
	NeedSync    bool
	Destroyable bool
	NoInstaSync bool
	Animations  []AnimModel
	Effects     []EffectData
}

type ObjectInfo struct {
	ID           int
	Life         int
	DestroyState int
	Animation    *AnimModel
	UseDate      int64
	Model        *ObjectModel
}

type BombPoint struct {
	Position   Half3
	EveryWhere bool
}

type MapModel struct {
	ID      int
	Objects []*ObjectModel
	Bombs   []BombPoint
}

type Equipment struct {
	WpnPrimary   int
	WpnSecondary int
	WpnMelee     int
	WpnExplosive int
	WpnSpecial   int
	Accessory    int
}

type PlayerModel struct {
	Slot           int
	Team           int
	Life           int
	MaxLife        int
	PlayerIDByUser int
	PlayerIDBySrv  int
	RespawnByUser  int
	RespawnBySrv   int
	Ping           int
	Latency        int
	WeaponID       int
	Accessory      int
	Extensions     int
	PlantDuration  float64
	DefuseDuration float64
	C4Time         float32
	Position          Half3
	LastPos           Half3
	LastPosAt         int64
	RespawnGraceUntil int64
	Client            string
	PlayerID          int64
	IsGM              bool
	RestoreKeep       bool
	StartTime      int64
	LastPing       int64
	LastDie        int64
	C4First        int64
	Equip          *Equipment
	Loadout        map[int]struct{}
	WeaponClass    int
	Dead           bool
	NeverRespawn   bool
	Integrity      bool
	Immortal       bool
}

type RoomModel struct {
	Players         [18]*PlayerModel
	Objects         [200]*ObjectInfo
	LastStartTick   int64
	UniqueRoomID    uint32
	RoomSeed        uint32
	ObjsSyncRound   int
	ServerRound     int
	SourceToMap     int
	ServerID        int
	RoomID          int
	ChannelID       int
	LastRound       int
	Bar1            int
	Bar2            int
	Default1        int
	Default2        int
	SlotDamage      [18]int
	DropCounter     int
	BotMode         bool
	HasC4           bool
	IsTeamSwap      bool
	MapID           int
	Rule            int
	RoomType        int
	Map             *MapModel
	BombPosition    Half3
	StartTime       int64
	LastObjsSync    int64
	LastPlayersSync int64
	Dropped         map[int]struct{}
	Kicked          map[int]struct{}
	BarefistOnly    bool
	LeaderSlot      int
}

type RoomRef struct {
	RoomID       int    `json:"roomId"`
	ChannelID    int    `json:"channelId"`
	ServerID     int    `json:"serverId"`
	UniqueRoomID uint32 `json:"uniqueRoomId"`
	RoomSeed     uint32 `json:"roomSeed"`
}

type DeathEntry struct {
	Slot        int        `json:"slot"`
	WeaponClass int        `json:"weaponClass"`
	DeathType   int        `json:"deathType"`
	Pos         [3]float32 `json:"pos"`
	AssistSlot  int        `json:"assistSlot"`
}

type GameSyncOut struct {
	Type       string       `json:"t"`
	Room       RoomRef      `json:"room"`
	Slot       int          `json:"slot,omitempty"`
	KillerSlot int          `json:"killerSlot,omitempty"`
	ObjectID   int          `json:"objectId,omitempty"`
	WeaponID   int          `json:"weaponId,omitempty"`
	KillerPos  [3]float32   `json:"killerPos,omitempty"`
	Deaths     []DeathEntry `json:"deaths,omitempty"`
	BombType   int          `json:"type,omitempty"`
	BombArea   int          `json:"bombArea,omitempty"`
	Pos        [3]float32   `json:"pos,omitempty"`
	DeathType  int          `json:"deathType,omitempty"`
	HitEnum    int          `json:"hitEnum,omitempty"`
	Damage     int          `json:"damage,omitempty"`
	Bar1       int          `json:"bar1,omitempty"`
	Bar2       int          `json:"bar2,omitempty"`
	UltraSync  int          `json:"ultraSync,omitempty"`
	SlotDamage []int        `json:"slotDamage,omitempty"`
	Ping       int          `json:"ping,omitempty"`
	Latency    int          `json:"latency,omitempty"`
	Portal     int          `json:"portal,omitempty"`
}

type WeaponsLoadout struct {
	Primary   int `json:"primary"`
	Secondary int `json:"secondary"`
	Melee     int `json:"melee"`
	Explosive int `json:"explosive"`
	Special   int `json:"special"`
}

type RespawnSyncIn struct {
	UniqueRoomID uint32          `json:"uniqueRoomId"`
	RoomSeed     uint32          `json:"roomSeed"`
	StartTick    int64           `json:"startTick"`
	Type         int             `json:"type"`
	Round        int             `json:"round"`
	Slot         int             `json:"slot"`
	RespawnCount int             `json:"respawnCount"`
	AccountID    *int            `json:"accountId,omitempty"`
	PlayerID     int64           `json:"playerId,omitempty"`
	IsGM         bool            `json:"isGm,omitempty"`
	CharaID      *int            `json:"charaId,omitempty"`
	HPBonus      int             `json:"hpBonus,omitempty"`
	C4SpeedKit   bool            `json:"c4SpeedKit,omitempty"`
	Weapons      *WeaponsLoadout `json:"weapons,omitempty"`
	Accessory    int             `json:"accessory,omitempty"`
	BarefistOnly *bool           `json:"barefistOnly,omitempty"`
	LeaderSlot   *int            `json:"leaderSlot,omitempty"`
}

type Sink interface {
	Send(peer string, data []byte, reliable bool)
	Game(m GameSyncOut)
	Log(line string)
	Warn(line string)
	Kick(peer string, reason string)
}

type Options struct {
	Config      *MatchConfig
	Data        *MatchData
	Now         func() int64
	Random      func() float64
	AllowRoom   func(uid, seed uint32) bool
	CipherBytes func() []byte
	HostPeer    func(room *RoomModel, peer string) bool
}

type Stats struct {
	Rx       uint64 `json:"rx"`
	Tx       uint64 `json:"tx"`
	Relayed  uint64 `json:"relayed"`
	Dropped  uint64 `json:"dropped"`
	Rejected uint64 `json:"rejected"`
}
