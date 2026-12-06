package game

import (
	"math/rand"
	"net"
	"strings"

	"pb-go/internal/auth"
	"pb-go/internal/proto/pb"
	"pb-go/internal/shared"
)

func RoomInfoBlock(r *RoomModel) []byte {
	w := pb.NewWriter(256).WriteD(uint32(r.RoomID))
	_ = auth.CSWriteU(w, r.Name, 46)
	w.WriteC(uint8(r.MapID)).
		WriteC(uint8(r.Rule)).
		WriteC(uint8(r.Stage)).
		WriteC(uint8(r.RoomType)).
		WriteC(uint8(r.State)).
		WriteC(uint8(r.GetVisiblePlayers())).
		WriteC(uint8(r.GetSlotCount())).
		WriteC(uint8(r.Ping)).
		WriteH(uint16(r.WeaponsFlag)).
		WriteD(uint32(r.GetFlag())).
		WriteH(0).
		WriteD(uint32(r.NewInt))
	w.WriteH(0)
	_ = auth.CSWriteU(w, r.LeaderName, 66)
	w.WriteD(uint32(r.KillTime)).
		WriteC(uint8(r.Limit)).
		WriteC(uint8(r.WatchRuleFlag)).
		WriteH(uint16(r.BalanceType)).
		WriteB(r.RandomMaps[:]).
		WriteC(5).
		WriteB(r.LeaderAddr[:]).
		WriteC(uint8(r.KillCam)).
		WriteH(0).
		Zeros(68)
	return w.Bytes()
}

func CreateRoomAck(errCode uint32, r *RoomModel) []byte {
	val := errCode
	if errCode == 0 && r != nil {
		val = uint32(r.RoomID)
	}
	w := pb.NewWriter(260).WriteH(3593).WriteD(val)
	if errCode != 0 || r == nil {
		return w.Bytes()
	}
	return w.WriteB(RoomInfoBlock(r)).Bytes()
}

func ChangeRoomInfoAck(r *RoomModel) []byte {
	w := pb.NewWriter(260).WriteH(3601).WriteB(RoomInfoBlock(r))
	if r.IsBotMode() {
		w.WriteC(uint8(r.AICount)).WriteC(uint8(r.AILevel))
	}
	return w.Bytes()
}

func RoomOptionInfoAck(r *RoomModel) []byte {
	w := pb.NewWriter(200).WriteH(3637).WriteC(0)
	_ = auth.CSWriteU(w, r.LeaderName, 66)
	w.WriteD(uint32(r.KillTime)).
		WriteC(uint8(r.Limit)).
		WriteC(uint8(r.WatchRuleFlag)).
		WriteH(uint16(r.BalanceType)).
		WriteB(r.RandomMaps[:]).
		WriteC(5).
		WriteB(r.LeaderAddr[:]).
		WriteC(uint8(r.KillCam)).
		WriteH(0).
		Zeros(68)
	return w.Bytes()
}

func RoomInfoAddAck(r *RoomModel) []byte {
	w := pb.NewWriter(200).WriteH(2568).WriteC(0)
	_ = auth.CSWriteU(w, r.LeaderName, 66)
	w.WriteC(uint8(r.KillTime)).
		WriteC(uint8(r.Rounds - 1)).
		WriteH(uint16(r.GetInBattleTime())).
		WriteC(uint8(r.Limit)).
		WriteC(uint8(r.WatchRuleFlag)).
		WriteH(uint16(r.BalanceType)).
		WriteB(r.RandomMaps[:]).
		WriteC(5).
		WriteB(r.LeaderAddr[:]).
		WriteC(uint8(r.KillCam)).
		WriteH(0).
		Zeros(68)
	return w.Bytes()
}

func playerSlotFields(w *pb.Writer, a *shared.Account, s *SlotModel, join bool) {
	c := a.Clan
	vt := uint8(s.ViewType)
	if join {
		vt = 0
	}
	authLvl := a.AuthLevel()
	if authLvl < 0 {
		authLvl = 0
	}
	w.WriteC(uint8(a.GetRank())).
		WriteD(uint32(c.ID)).
		WriteD(uint32(a.ClanAccess)).
		WriteC(uint8(c.Rank)).
		WriteD(c.Logo).
		WriteC(uint8(a.CafePC)).
		WriteC(0).
		WriteQ(a.Effects).
		WriteC(uint8(c.Effect)).
		WriteC(vt).
		WriteC(uint8(a.Config.Nations)).
		WriteC(0).
		WriteD(uint32(a.Equipment.NameCardID)).
		WriteC(uint8(a.Bonus.NickBorderColor)).
		WriteC(uint8(authLvl)).
		WriteC(0)
	_ = auth.CSWriteU(w, c.Name, 34)
	w.WriteC(uint8(s.ID))
	_ = auth.CSWriteU(w, a.Nickname, 66)
	w.WriteC(uint8(a.NickColor)).
		WriteC(uint8(a.Bonus.MuzzleColor)).
		WriteC(0).
		WriteC(0xff).
		WriteC(0xff)
}

func JoinRoomAck(errCode uint32, a *shared.Account, r *RoomModel) []byte {
	w := pb.NewWriter(3200).WriteH(3586).WriteH(0).WriteD(errCode)
	if errCode != 0 || a == nil || r == nil {
		return w.Bytes()
	}
	w.WriteC(18)
	for _, s := range r.Slots {
		w.WriteC(uint8(s.Team))
	}
	w.WriteC(18)
	for _, s := range r.Slots {
		var p *shared.Account
		if s.PlayerID > 0 {
			p = r.Svc.GetAccount(s.PlayerID)
		}
		if p != nil && s.Stealth && !a.IsGM() && s.ID != a.SlotID {
			w.WriteC(SlotStateEMPTY).Zeros(10).WriteD(0xffffffff).Zeros(55).WriteC(uint8(s.ID)).Zeros(66).WriteC(0).WriteC(0).WriteC(0).WriteC(0xff).WriteC(0xff)
			continue
		}
		w.WriteC(uint8(s.ClientState()))
		if p != nil {
			playerSlotFields(w, p, s, true)
		} else {
			w.Zeros(10).WriteD(0xffffffff).Zeros(55).WriteC(uint8(s.ID)).Zeros(66).WriteC(0).WriteC(0).WriteC(0).WriteC(0xff).WriteC(0xff)
		}
	}
	w.WriteC(uint8(r.KillCam)).WriteC(0).WriteC(0).WriteC(uint8(r.GetSlotCount())).WriteC(uint8(r.Leader)).WriteC(uint8(r.CountdownTimeLeft())).WriteC(4).Zeros(4)
	var blob [247]byte
	copy(blob[:], RoomInfoBlock(r))
	w.WriteB(blob[71:246]).WriteB(blob[0:71])
	return w.WriteC(uint8(a.SlotID)).Bytes()
}

func SlotOneInfoAck(a *shared.Account, r *RoomModel) []byte {
	s := r.Slots[a.SlotID]
	w := pb.NewWriter(160).WriteH(3588).WriteH(0).WriteC(uint8(s.Team)).WriteC(uint8(s.ClientState()))
	playerSlotFields(w, a, s, false)
	return w.Bytes()
}

func SlotInfoAck(r *RoomModel, hideStealth bool) []byte {
	if r.GetLeader() == nil {
		r.SetNewLeader(-1, SlotStateEMPTY, r.Leader, false)
	}
	w := pb.NewWriter(1400).WriteH(3595).WriteC(uint8(r.Leader))
	for _, s := range r.Slots {
		hidden := hideStealth && s.Stealth
		var a *shared.Account
		if s.PlayerID > 0 && !hidden {
			a = r.Svc.GetAccount(s.PlayerID)
		}
		cs := s.ClientState()
		if hidden {
			cs = SlotStateEMPTY
		}
		w.WriteH(36).WriteC(uint8(cs))
		if a == nil {
			w.Zeros(10).WriteD(0xffffffff).Zeros(22)
			continue
		}
		c := a.Clan
		cnLen := auth.UTF16Len(c.Name) * 2
		w.WriteC(uint8(a.GetRank())).
			WriteD(uint32(c.ID)).
			WriteD(uint32(a.ClanAccess)).
			WriteC(uint8(c.Rank)).
			WriteD(c.Logo).
			WriteC(uint8(a.CafePC)).
			WriteC(0).
			WriteQ(a.Effects).
			WriteC(uint8(c.Effect)).
			WriteC(uint8(s.ViewType)).
			WriteC(uint8(a.Config.Nations)).
			WriteC(0).
			WriteD(uint32(a.Equipment.NameCardID)).
			WriteC(uint8(a.Bonus.NickBorderColor)).
			WriteC(uint8(a.CountryFlags)).
			WriteC(0).
			WriteC(uint8(cnLen))
		_ = auth.CSWriteU(w, c.Name, cnLen)
	}
	for _, s := range r.Slots {
		w.WriteC(uint8(r.ValidateTeam(s.Team, s.Team)))
	}
	return w.Bytes()
}

type SlotChange struct {
	OldID    int
	NewID    int
	OldState int
	NewState int
}

func TeamBalanceAck(list []SlotChange, leader, typ int) []byte {
	w := pb.NewWriter(16 + len(list)*4).WriteH(3622).WriteC(uint8(typ)).WriteC(uint8(leader)).WriteC(uint8(len(list)))
	for _, c := range list {
		w.WriteC(uint8(c.OldID)).WriteC(uint8(c.NewID)).WriteC(uint8(c.OldState)).WriteC(uint8(c.NewState))
	}
	return w.Bytes()
}

func ErrAck(op uint16, errCode uint32) []byte {
	return pb.NewWriter(8).WriteH(op).WriteD(errCode).Bytes()
}

func LoadingStartAck() []byte         { return ErrAck(3659, 0) }
func KickBattlePlayerAck(e uint32) []byte { return ErrAck(3076, e) }
func ChangeSlotAck(e uint32) []byte   { return ErrAck(3605, e) }
func ReadyBattleAck(e uint32) []byte  { return pb.NewWriter(10).WriteH(5124).WriteH(0).WriteC(0).WriteD(e).Bytes() }
func CountdownAck(typ int) []byte     { return pb.NewWriter(4).WriteH(5126).WriteC(uint8(typ)).Bytes() }
func LeaveP2PAck(leader int) []byte   { return ErrAck(5149, uint32(leader)) }
func PingAck(b []byte) []byte         { return pb.NewWriter(24).WriteH(5147).WriteB(b).Bytes() }

func UserEquipmentAck(r *RoomModel, s *SlotModel) []byte {
	w := pb.NewWriter(120).WriteH(3667).WriteH(0)
	if s == nil || s.Equipment == nil {
		return w.WriteD(0x08000000).Bytes()
	}
	e := s.Equipment
	w.WriteD(0).WriteQ(0).WriteD(0).WriteC(10)
	team := r.ValidateTeam(s.Team, s.Team)
	if team == TeamFR {
		w.WriteD(uint32(e.CharaRedID))
	} else {
		w.WriteD(uint32(e.CharaBlueID))
	}
	for _, v := range []int{e.PartHead, e.PartFace, e.PartJacket, e.PartPocket, e.PartGlove, e.PartBelt, e.PartHolster, e.PartSkin, e.BeretItem} {
		w.WriteD(uint32(v))
	}
	w.WriteC(8)
	for _, v := range []int{e.WeaponPrimary, e.WeaponSecondary, e.WeaponMelee, e.WeaponExplosive, e.WeaponSpecial, 0, 0, 0} {
		w.WriteD(uint32(v))
	}
	return w.WriteC(2).WriteD(uint32(e.CharaRedID)).WriteD(uint32(e.CharaBlueID)).WriteC(uint8(s.ID)).Bytes()
}

var weaponDefaults = [5]int{103004, 202022, 301012, 407001, 508002}

func safeWeapon(id, c int) int {
	if id != 0 && (id/100000)%100 == c {
		return id
	}
	return weaponDefaults[c-1]
}

func safePart(id, c int) int {
	if id != 0 && (id/100000)%100 == c {
		return id
	}
	return 1000000000 + c*100000
}

func startGameEntry(w *pb.Writer, r *RoomModel, s *SlotModel) {
	e := s.Equipment
	chara := e.CharaBlueID
	if r.ValidateTeam(s.Team, s.teamOrZero()) == TeamFR {
		chara = e.CharaRedID
	}
	w.WriteD(uint32(chara)).
		WriteD(uint32(safeWeapon(e.WeaponPrimary, 1))).
		WriteD(uint32(safeWeapon(e.WeaponSecondary, 2))).
		WriteD(uint32(safeWeapon(e.WeaponMelee, 3))).
		WriteD(uint32(safeWeapon(e.WeaponExplosive, 4))).
		WriteD(uint32(safeWeapon(e.WeaponSpecial, 5))).
		WriteD(0).WriteD(0).WriteD(0).WriteD(uint32(chara))
	parts := []int{e.PartHead, e.PartFace, e.PartJacket, e.PartPocket, e.PartGlove, e.PartBelt, e.PartHolster, e.PartSkin}
	for i, v := range parts {
		w.WriteD(uint32(safePart(v, 7+i)))
	}
	w.WriteD(0).WriteB([]byte{100, 100, 100, 100, 100, 100, 100, 100}).Zeros(39)
}

func (s *SlotModel) teamOrZero() int { return s.Team }

func StartGameAck(r *RoomModel, forGM bool) []byte {
	w := pb.NewWriter(2600).WriteH(5127).WriteH(0).WriteC(18)
	for _, s := range r.Slots {
		w.WriteD(uint32(s.AllKills))
	}
	w.WriteC(18)
	for _, s := range r.Slots {
		w.WriteC(uint8(s.Team))
	}
	var ready []*SlotModel
	for _, s := range r.Slots {
		if s.State < SlotStateREADY || s.Equipment == nil || (s.Stealth && !forGM) {
			continue
		}
		if a := r.Svc.GetAccount(s.PlayerID); a != nil && a.SlotID == s.ID {
			ready = append(ready, s)
		}
	}
	w.WriteC(uint8(len(ready)))
	for _, s := range ready {
		w.WriteC(uint8(s.ID))
		startGameEntry(w, r, s)
	}
	return w.WriteC(uint8(r.MapID)).WriteC(uint8(r.Rule)).WriteC(uint8(r.Stage)).WriteC(uint8(r.RoomType)).WriteC(0).Bytes()
}

func StartGameTransAck(r *RoomModel, s *SlotModel, a *shared.Account) []byte {
	w := pb.NewWriter(140).WriteH(5128).WriteH(0).WriteD(uint32(a.PlayerID)).WriteC(2).WriteC(uint8(s.ID))
	startGameEntry(w, r, s)
	return w.Bytes()
}

var prestartTail = []byte{
	0x02, 0x14, 0x03, 0x15, 0x04, 0x16, 0x05, 0x17, 0x06, 0x18, 0x07, 0x19,
	0x08, 0x1a, 0x09, 0x1b, 0x0a, 0x1c, 0x0b, 0x1d, 0x0c, 0x1e, 0x0d, 0x1f,
	0x0e, 0x20, 0x0f, 0x21, 0x10, 0x22, 0x11, 0x00, 0x12, 0x01, 0x13,
}

func ip4Bytes(host string) []byte {
	h := strings.TrimSpace(host)
	if ip := net.ParseIP(h); ip != nil {
		if v4 := ip.To4(); v4 != nil {
			return []byte{v4[0], v4[1], v4[2], v4[3]}
		}
	}
	return []byte{127, 0, 0, 1}
}

func PreStartBattleAck(a *shared.Account, r *RoomModel, advertiseHost string, udpType, matchPort int, self bool) []byte {
	w := pb.NewWriter(80).WriteH(5130)
	if a == nil || r == nil || !r.IsPreparing() {
		return w.WriteD(0).Bytes()
	}
	host := ip4Bytes(advertiseHost)
	ut := udpType
	if r.RoomType == RoomCondTutorial {
		ut = 1
	}
	w.WriteD(1).
		WriteD(uint32(a.SlotID)).
		WriteC(uint8(ut)).
		WriteB(host).
		WriteB(host).
		WriteH(uint16(matchPort)).
		WriteD(r.UniqueRoomID).
		WriteD(r.Seed)
	if self {
		w.WriteB(prestartTail)
	}
	return w.Bytes()
}

func dinoBlock(w *pb.Writer, r *RoomModel, dinos []int, bot bool) {
	if bot {
		w.WriteB([]byte{0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff})
		return
	}
	if !r.IsDinoMode("") {
		w.Zeros(10)
		return
	}
	trex := r.TRex
	if len(dinos) == 1 || r.IsDinoMode("CC") {
		trex = 255
	}
	w.WriteC(uint8(trex)).WriteC(10)
	var listed []int
	for _, i := range dinos {
		if (i != r.TRex && r.IsDinoMode("DE")) || r.IsDinoMode("CC") {
			listed = append(listed, i)
		}
	}
	for _, i := range listed {
		w.WriteC(uint8(i))
	}
	pad := 8 - len(listed)
	if trex == 255 {
		pad--
	}
	for i := 0; i < pad; i++ {
		w.WriteC(0xff)
	}
	w.WriteC(0xff)
}

func StartBattleAck(r *RoomModel, s *SlotModel, dinos []int) []byte {
	w := pb.NewWriter(64).WriteH(5132).WriteH(0).WriteD(0).WriteC(0).WriteC(0)
	dinoBlock(w, r, dinos, false)
	return w.WriteC(0).WriteD(0).WriteC(2).WriteH(uint16(r.FrRounds)).WriteH(uint16(r.CtRounds)).
		WriteC(2).WriteH(uint16(r.FrRounds)).WriteH(uint16(r.CtRounds)).WriteD(0).WriteC(0).WriteC(uint8(s.ID)).Bytes()
}

func swapFlag(r *RoomModel) int {
	if r.IsTeamSwap() && r.FrRounds+r.CtRounds == SWAP_ROUNDS[r.KillTime&15] && !r.SwapRound {
		return 3
	}
	return 0
}

func charaList(w *pb.Writer, r *RoomModel) {
	for _, s := range r.Slots {
		e := s.Equipment
		fr := s.Team == TeamFR
		if e != nil {
			if fr {
				if r.SwapRound {
					w.WriteD(uint32(e.CharaRedID))
				} else {
					w.WriteD(uint32(e.CharaBlueID))
				}
			} else {
				if r.SwapRound {
					w.WriteD(uint32(e.CharaBlueID))
				} else {
					w.WriteD(uint32(e.CharaRedID))
				}
			}
		} else {
			if fr {
				if r.SwapRound {
					w.WriteD(601001)
				} else {
					w.WriteD(602002)
				}
			} else {
				if r.SwapRound {
					w.WriteD(602002)
				} else {
					w.WriteD(601001)
				}
			}
		}
	}
}

func RoundPreStartAck(r *RoomModel, dinos []int) []byte {
	w := pb.NewWriter(128).WriteH(5151).WriteD(r.GetSlotsFlag(false, false))
	dinoBlock(w, r, dinos, r.IsBotMode())
	w.WriteC(uint8(swapFlag(r)))
	if r.IsTeamSwap() {
		charaList(w, r)
	}
	return w.Bytes()
}

func GeneratorInfoAck(r *RoomModel) []byte {
	w := pb.NewWriter(64).WriteH(5167).WriteH(uint16(r.Bar1)).WriteH(uint16(r.Bar2))
	for _, s := range r.Slots {
		w.WriteH(uint16(s.DamageBar1))
	}
	return w.Bytes()
}

func RoundStartAck(r *RoomModel) []byte {
	w := pb.NewWriter(128).WriteH(5153).
		WriteC(uint8(r.Rounds)).
		WriteD(uint32(r.GetInBattleTimeLeft())).
		WriteD(r.GetSlotsFlag(true, false)).
		WriteC(uint8(swapFlag(r))).
		WriteH(uint16(r.FrRounds)).
		WriteH(uint16(r.CtRounds))
	charaList(w, r)
	return w.Bytes()
}

func RecordAck(r *RoomModel) []byte {
	w := pb.NewWriter(128).WriteH(5163)
	teamStats(w, r)
	return w.Bytes()
}

func RespawnAck(r *RoomModel, s *SlotModel) []byte {
	e := s.Equipment
	roomSpawns := r.SpawnsCount
	r.SpawnsCount++
	s.SpawnsCount++
	w := pb.NewWriter(112).WriteH(5138).WriteD(uint32(s.ID)).WriteD(uint32(roomSpawns)).WriteD(uint32(s.SpawnsCount))
	for _, v := range []int{e.WeaponPrimary, e.WeaponSecondary, e.WeaponMelee, e.WeaponExplosive, e.WeaponSpecial} {
		w.WriteD(uint32(v))
	}
	w.WriteD(0).WriteD(0).WriteD(0).WriteB([]byte{0x64, 0x64, 0x64, 0x64, 0x64, 0, 0, 0})
	if r.ValidateTeam(s.Team, s.Team) == TeamFR {
		w.WriteD(uint32(e.CharaRedID))
	} else {
		w.WriteD(uint32(e.CharaBlueID))
	}
	for _, v := range []int{e.PartHead, e.PartFace, e.PartJacket, e.PartPocket, e.PartGlove, e.PartBelt, e.PartHolster, e.PartSkin, e.BeretItem, e.AccessoryID} {
		w.WriteD(uint32(v))
	}
	return w.Bytes()
}

type FragEntry struct {
	Victim      int
	WeaponClass int
	HitspotInfo int
	KillFlag    int
	Unk         int
	X, Y, Z     float32
	Assist      int
	Unks        []byte
}

type FragInfo struct {
	KillingType int
	KillsCount  int
	KillerIdx   int
	Weapon      int
	X, Y, Z     float32
	Flag        int
	Unk         int
	Frags       []FragEntry
	Score       int
}

func teamStats(w *pb.Writer, r *RoomModel) {
	w.WriteH(uint16(r.FrKills)).WriteH(uint16(r.FrDeaths)).WriteH(uint16(r.FrAssists)).
		WriteH(uint16(r.CtKills)).WriteH(uint16(r.CtDeaths)).WriteH(uint16(r.CtAssists))
	for _, s := range r.Slots {
		w.WriteH(uint16(s.AllKills)).WriteH(uint16(s.AllDeaths)).WriteH(uint16(s.AllAssists))
	}
}

func DeathAck(r *RoomModel, k *FragInfo, ks *SlotModel) []byte {
	w := pb.NewWriter(256).WriteH(5136).
		WriteC(uint8(k.KillingType)).
		WriteC(uint8(k.KillsCount)).
		WriteC(uint8(k.KillerIdx)).
		WriteD(uint32(k.Weapon)).
		WriteT(k.X).WriteT(k.Y).WriteT(k.Z).
		WriteC(uint8(k.Flag)).WriteC(uint8(k.Unk))
	for _, f := range k.Frags {
		w.WriteC(uint8(f.Victim)).
			WriteC(uint8(f.WeaponClass)).
			WriteC(uint8(f.HitspotInfo)).
			WriteH(uint16(f.KillFlag)).
			WriteC(uint8(f.Unk)).
			WriteT(f.X).WriteT(f.Y).WriteT(f.Z).
			WriteC(uint8(f.Assist)).
			WriteB(f.Unks)
	}
	teamStats(w, r)
	kol := ks.KillsOnLife
	kl := uint8(0)
	if kol == 2 {
		kl = 1
	} else if kol == 3 {
		kl = 2
	} else if kol > 3 {
		kl = 3
	}
	return w.WriteC(kl).WriteH(uint16(k.Score)).Bytes()
}

func GiveUpBattleAck(a *shared.Account, motive int) []byte {
	season := a.Statistic.Season
	if season == nil {
		season = shared.NewStat(shared.StatSeason)
	}
	basic := a.Statistic.Basic
	if basic == nil {
		basic = shared.NewStat(shared.StatBasic)
	}
	return pb.NewWriter(48).WriteH(5134).
		WriteD(uint32(a.SlotID)).
		WriteC(uint8(motive)).
		WriteQ(uint64(a.Exp)).
		WriteD(uint32(a.Rank)).
		WriteD(uint32(a.Gold)).
		WriteD(uint32(season["escapesCount"])).
		WriteD(uint32(basic["escapesCount"])).
		WriteD(0).WriteC(0).Bytes()
}

func RoundEndAck(r *RoomModel, winner, motive int) []byte {
	w := pb.NewWriter(16).WriteH(5155).WriteC(uint8(winner)).WriteC(uint8(motive))
	if r.IsDinoMode("DE") {
		w.WriteH(uint16(r.FrDino)).WriteH(uint16(r.CtDino))
	} else if r.RoomType != RoomCondDeathMatch && r.RoomType != RoomCondFreeForAll {
		w.WriteH(uint16(r.FrRounds)).WriteH(uint16(r.CtRounds))
	} else {
		w.WriteH(uint16(r.FrKills)).WriteH(uint16(r.CtKills))
	}
	for _, s := range r.Slots {
		if s.SpecGM {
			s.FirstRespawn = true
		}
	}
	return w.Bytes()
}

func InitBotRank(level int) int {
	if level >= 1 && level <= 10 {
		lo := (level - 1) * 5
		return lo + rand.Intn(4)
	}
	return 52
}

func EndBattleAck(a *shared.Account, r *RoomModel, winner int, slotFlag, missionFlag uint32, bot bool, result []byte) []byte {
	_ = bot
	s := r.Slots[a.SlotID]
	mode := r.RoomType / 4
	if r.RoomType == RoomCondBattleRoyale {
		mode = 11
	}
	w := pb.NewWriter(1200).WriteH(5140).WriteD(slotFlag).WriteC(uint8(winner)).WriteB(result).WriteD(missionFlag)
	switch mode {
	case 2, 3, 4, 5, 7, 8, 12, 13, 15, 16, 17, 18, 19:
		switch {
		case r.IsDinoMode("DE"):
			w.WriteH(uint16(r.FrDino)).WriteH(uint16(r.CtDino))
		case r.IsDinoMode("CC"):
			w.WriteH(uint16(r.FrKills)).WriteH(uint16(r.CtKills))
		default:
			w.WriteH(uint16(r.FrRounds)).WriteH(uint16(r.CtRounds))
		}
		w.WriteH(0).WriteH(0).Zeros(36)
	}
	switch mode {
	case 0, 7, 9, 10, 12:
	default:
		w.Zeros(36)
	}
	w.Zeros(5)
	rw := r.SlotRewards
	for i := 0; i < 5; i++ {
		if rw != nil {
			w.WriteC(uint8(rw.Slots[i]))
		} else {
			w.WriteC(0xff)
		}
	}
	for i := 0; i < 5; i++ {
		if rw != nil {
			w.WriteD(uint32(rw.Items[i]))
		} else {
			w.WriteD(0)
		}
	}
	lvl := r.AILevel
	if r.IsStartingMatch() {
		lvl = r.IngameAILevel
	}
	for _, x := range r.Slots {
		var p *shared.Account
		if x.PlayerID > 0 {
			p = r.Svc.GetAccount(x.PlayerID)
		}
		rank := InitBotRank(lvl)
		if p != nil {
			rank = p.GetRank()
		}
		w.WriteC(uint8(rank)).WriteH(0).WriteD(1)
	}
	w.Zeros(72).Zeros(36)
	c := a.Clan
	nickLen := auth.UTF16Len(a.Nickname) * 2
	w.WriteC(uint8(nickLen))
	_ = auth.CSWriteU(w, a.Nickname, nickLen)
	w.WriteD(uint32(a.GetDisplayRank())).
		WriteD(uint32(a.GetRank())).
		WriteD(uint32(a.Gold)).
		WriteQ(uint64(a.Exp)).
		WriteD(0).WriteC(0).WriteQ(0).WriteC(0).WriteC(0).
		WriteD(uint32(a.Tags)).
		WriteD(uint32(a.Cash)).
		WriteD(uint32(c.ID)).
		WriteD(uint32(a.ClanAccess)).
		WriteD(0).WriteD(0).
		WriteC(uint8(a.CafePC)).
		WriteC(0)
	cnameLen := auth.UTF16Len(c.Name) * 2
	w.WriteC(uint8(cnameLen))
	_ = auth.CSWriteU(w, c.Name, cnameLen)
	w.WriteC(uint8(c.Rank)).WriteC(uint8(c.Unit)).WriteD(c.Logo).WriteC(uint8(c.NameColor)).WriteC(uint8(c.Effect))

	season := a.Statistic.Season
	if season == nil {
		season = shared.NewStat(shared.StatSeason)
	}
	basic := a.Statistic.Basic
	if basic == nil {
		basic = shared.NewStat(shared.StatBasic)
	}
	for _, st := range []shared.Stat{season, basic} {
		for _, f := range recordFields {
			w.WriteD(uint32(st[f]))
		}
	}
	red := a.Character.GetCharacter(a.Equipment.CharaRedID)
	blue := a.Character.GetCharacter(a.Equipment.CharaBlueID)
	redSlot, blueSlot := uint8(0), uint8(1)
	if red != nil {
		redSlot = uint8(red.Slot)
	}
	if blue != nil {
		blueSlot = uint8(blue.Slot)
	}
	w.WriteC(redSlot).WriteC(blueSlot)
	w.WriteB(auth.EquipmentDataChara(a.Inventory, a.Equipment.DinoItem)).
		WriteB(auth.EquipmentDataChara(a.Inventory, a.Equipment.SprayID)).
		WriteB(auth.EquipmentDataChara(a.Inventory, a.Equipment.NameCardID))
	w.WriteD(0).Zeros(3)
	w.WriteC(uint8(a.Event.LastPlaytimeFinish)).WriteD(uint32(a.Event.LastPlaytimeValue))

	ws := a.Statistic.Weapon
	if ws == nil {
		ws = shared.NewStat(shared.StatWeapon)
	}
	for _, pair := range [][2]string{
		{"assaultKills", "assaultDeaths"},
		{"smgKills", "smgDeaths"},
		{"sniperKills", "sniperDeaths"},
		{"shotgunKills", "shotgunDeaths"},
		{"machinegunKills", "machinegunDeaths"},
		{"shieldKills", "shieldDeaths"},
	} {
		w.WriteD(uint32(ws[pair[0]])).WriteD(uint32(ws[pair[1]])).Zeros(24)
	}
	w.WriteC(0).WriteC(0).WriteH(0).WriteH(0).WriteH(0).WriteC(0).Zeros(16).WriteC(0)
	if mode == 11 {
		b := a.Statistic.Battlecup
		if b == nil {
			b = shared.NewStat(shared.StatBattlecup)
		}
		for _, f := range []string{"matches", "matchWins", "matchLoses", "killsCount", "deathsCount", "headshotsCount", "assistsCount", "escapesCount", "matchWins", "averageDamage", "playTime", "matches"} {
			w.WriteD(uint32(b[f]))
		}
	}
	if mode == 8 {
		b := a.Statistic.Acemode
		if b == nil {
			b = shared.NewStat(shared.StatAcemode)
		}
		for _, f := range []string{"matches", "matchWins", "matchLoses", "kills", "deaths", "headshots", "assists", "escapes", "winstreaks"} {
			w.WriteD(uint32(b[f]))
		}
	}
	sp, bbp := uint16(0), uint16(0)
	if s != nil {
		sp = uint16(s.SeasonPoint)
		bbp = uint16(s.BonusBattlePass)
	}
	return w.WriteH(sp).WriteH(bbp).Zeros(21).WriteD(0).WriteH(uint16(600 + a.InventoryPlus + 8)).Bytes()
}

func BombInstallAck(slot, zone, unk int, x, y, z float32) []byte {
	return pb.NewWriter(32).WriteH(5157).WriteD(uint32(slot)).WriteC(uint8(zone)).WriteH(uint16(unk)).WriteT(x).WriteT(y).WriteT(z).Bytes()
}

func BombUninstallAck(slot int) []byte {
	return pb.NewWriter(8).WriteH(5159).WriteD(uint32(slot)).Bytes()
}
