package auth

import (
	"encoding/binary"
	"fmt"
	"log"
	"sort"
	"strconv"
	"time"
	"unicode/utf16"

	"pb-go/internal/proto/pb"
	"pb-go/internal/shared"
)

func EquipmentDataChara(inv *shared.PlayerInventory, itemID int) []byte {
	w := pb.NewWriter(8)
	it := (*shared.ItemsModel)(nil)
	if inv != nil {
		it = inv.GetItem(itemID)
	}
	if it == nil {
		w.WriteD(uint32(itemID)).WriteD(0)
	} else {
		w.WriteD(uint32(it.ID)).WriteD(uint32(it.ObjectID))
	}
	return w.Bytes()
}

func EquipmentData(inv *shared.PlayerInventory, itemID int) []byte {
	w := pb.NewWriter(8)
	it := (*shared.ItemsModel)(nil)
	if inv != nil {
		it = inv.GetItem(itemID)
	}
	if it == nil {
		w.WriteD(0).WriteD(uint32(itemID))
	} else {
		w.WriteD(uint32(it.ObjectID)).WriteD(uint32(it.ID))
	}
	return w.Bytes()
}

func CSWriteU(w *pb.Writer, text string, count int) error {
	u := utf16.Encode([]rune(text))
	if len(u)*2 > count {
		return fmt.Errorf("WriteU overflow: %d > %d", len(u)*2, count)
	}
	w.WriteU(text, count)
	return nil
}

func CSWriteN16(w *pb.Writer, text string, count int) {
	u := utf16.Encode([]rune(text))
	for _, ch := range u {
		w.WriteH(ch)
	}
	if count > len(u) {
		w.Zeros(count - len(u))
	}
}

func UTF16Len(text string) int {
	return len(utf16.Encode([]rune(text)))
}

// QuestingInfo builds the 89-byte mission status block.
func QuestingInfo(d *shared.DataStore, m *shared.PlayerMissions) []byte {
	w := pb.NewWriter(89)
	w.WriteC(uint8(m.ActualMission))
	for i := 0; i < 4; i++ {
		w.WriteC(uint8(m.At(i).CurrentCard))
	}
	for i := 0; i < 4; i++ {
		s := m.At(i)
		if d != nil {
			flags := d.MissionCardFlags(s.CardSetID, s.Progress[:])
			w.WriteB(flags[:])
		} else {
			w.Zeros(20)
		}
	}
	for i := 0; i < 4; i++ {
		w.WriteC(uint8(m.At(i).CardSetID))
	}
	return w.Bytes()
}

// WriteUserInfoBasic writes the 185-byte USER_INFO_BASIC block shared by 2317 (Auth) and 2371 (Game).
func WriteUserInfoBasic(w *pb.Writer, a *shared.Account, clan shared.ClanModel, gameLogo bool) error {
	if err := CSWriteU(w, a.Nickname, 66); err != nil {
		return err
	}
	logo := clan.Logo
	if gameLogo && clan.ID == 0 {
		logo = 0xffffffff
	}
	w.WriteD(uint32(a.GetDisplayRank())).
		WriteD(uint32(a.GetRank())).
		WriteD(uint32(a.Gold)).
		WriteD(0).
		WriteQ(uint64(a.Exp)).
		WriteD(0).
		WriteC(0).
		WriteQ(0).
		WriteC(0).
		WriteC(0).
		WriteD(uint32(a.Tags)).
		WriteH(0).
		WriteD(0).
		WriteH(uint16(a.InventoryPlus)).
		WriteD(0).
		WriteD(uint32(a.Cash)).
		WriteD(uint32(clan.ID)).
		WriteD(uint32(a.ClanAccess)).
		WriteD(0).
		WriteD(0).
		WriteC(uint8(a.CafePC)).
		WriteC(0)
	if err := CSWriteU(w, clan.Name, 34); err != nil {
		return err
	}
	w.WriteC(uint8(clan.Rank)).
		WriteC(uint8(clan.Unit)).
		WriteD(logo).
		WriteC(uint8(clan.NameColor)).
		WriteC(uint8(clan.Effect))
	return nil
}

func checkEventVisit(a *shared.Account, ev *shared.EventVisitModel, date uint32, now time.Time) []byte {
	w := pb.NewWriter(9)
	pe := a.Event
	loc := now.Location()
	if ev != nil && pe != nil && shared.VisitEventEnabled(ev, now) {
		n1 := shared.NowNum(shared.ConvertDate(strconv.FormatUint(uint64(date), 10), loc), "yyMMdd")
		n2 := shared.NowNum(shared.ConvertDate(strconv.FormatUint(uint64(pe.LastVisitDate), 10), loc), "yyMMdd")
		canCheck := uint8(2)
		if n2 < n1 {
			canCheck = 1
		}
		w.WriteD(uint32(ev.ID)).
			WriteC(uint8(pe.LastVisitCheckDay)).
			WriteC(uint8(pe.LastVisitCheckDay - 1)).
			WriteC(canCheck).
			WriteC(uint8(pe.LastVisitSeqType)).
			WriteC(1)
	} else {
		w.Zeros(9)
	}
	return w.Bytes()
}

func attendanceData(a *shared.Account, d *shared.DataStore, shop *shared.ShopStore, ev *shared.EventVisitModel, now time.Time) []byte {
	w := pb.NewWriter(468)
	if ev != nil && shared.VisitEventEnabled(ev, now) {
		var next *shared.EventVisitModel
		if d != nil {
			next = d.VisitEventByID(ev.ID + 1)
		}
		w.WriteU(ev.Title, 70)
		var nextBegin, nextEnd uint32
		if next != nil {
			nextBegin = uint32(next.BeginDate)
			nextEnd = uint32(next.EndedDate)
		}
		w.WriteC(uint8(a.Event.LastVisitCheckDay)).
			WriteC(uint8(ev.Checks)).
			WriteD(uint32(ev.ID)).
			WriteD(uint32(ev.BeginDate)).
			WriteD(uint32(ev.EndedDate)).
			WriteD(nextBegin).
			WriteD(nextEnd).
			WriteD(0)
		for i := 0; i < 31; i++ {
			box := ev.Boxes[i]
			var rewards []uint32
			for _, goodID := range []int{box.Reward1, box.Reward2} {
				if goodID == 0 {
					continue
				}
				if shop != nil && !shop.IsPackedGood(goodID) {
					log.Printf("[auth-go] Attendance day %d: skipped good %d (not packed)", i+1, goodID)
					continue
				}
				rewards = append(rewards, uint32(goodID))
			}
			both := uint8(0)
			if box.IsBothReward && len(rewards) > 1 {
				both = 1
			}
			var r0, r1 uint32
			if len(rewards) > 0 {
				r0 = rewards[0]
			}
			if len(rewards) > 1 {
				r1 = rewards[1]
			}
			w.WriteC(both).WriteC(uint8(len(rewards))).WriteH(0).WriteD(r0).WriteD(r1)
		}
	} else {
		w.Zeros(468)
	}
	return w.Bytes()
}

// GetUserInfoAck builds opcode 2317 (PROTOCOL_BASE_GET_USER_INFO_ACK).
func GetUserInfoAck(a *shared.Account, clan shared.ClanModel, d *shared.DataStore, shop *shared.ShopStore, eventVisit *shared.EventVisitModel, enableBlood bool, now time.Time) ([]byte, error) {
	w := pb.NewWriter(2400)
	w.WriteH(2317).WriteH(0).WriteD(0)

	st := a.Statistic
	basic := st.Basic
	if basic == nil {
		basic = shared.NewStat(shared.StatBasic)
	}
	season := st.Season
	if season == nil {
		season = shared.NewStat(shared.StatSeason)
	}
	weapon := st.Weapon
	if weapon == nil {
		weapon = shared.NewStat(shared.StatWeapon)
	}
	if st.Battlecup == nil {
		st.Battlecup = shared.NewStat(shared.StatBattlecup)
	}
	if st.Acemode == nil {
		st.Acemode = shared.NewStat(shared.StatAcemode)
	}
	bc := st.Battlecup
	ace := st.Acemode

	date := shared.NowNum(a.LastLoginDate, "yyMMddHHmm")
	w.WriteD(0).WriteD(0).WriteC(0).Zeros(127).WriteC(0)
	w.WriteD(0).WriteD(1).WriteH(0).WriteD(uint32(now.Hour()*60 + now.Minute())).WriteC(0)
	w.Zeros(21).Zeros(152).Zeros(152)

	w.WriteD(uint32(bc["matches"])).
		WriteD(uint32(shared.BCWinRatio(bc))).
		WriteD(uint32(bc["matchLoses"])).
		WriteD(uint32(bc["killsCount"])).
		WriteD(uint32(bc["deathsCount"])).
		WriteD(uint32(bc["headshotsCount"])).
		WriteD(uint32(bc["assistsCount"])).
		WriteD(uint32(bc["escapesCount"])).
		WriteD(uint32(shared.BCKDRatio(bc))).
		WriteD(uint32(bc["matchWins"])).
		WriteD(uint32(bc["averageDamage"])).
		WriteD(uint32(bc["playTime"]))

	w.WriteD(uint32(ace["matches"])).
		WriteD(uint32(ace["matchWins"])).
		WriteD(uint32(ace["matchLoses"])).
		WriteD(uint32(ace["kills"])).
		WriteD(uint32(ace["deaths"])).
		WriteD(uint32(ace["headshots"])).
		WriteD(uint32(ace["assists"])).
		WriteD(uint32(ace["escapes"])).
		WriteD(uint32(ace["winstreaks"]))

	w.Zeros(5).WriteC(0).WriteH(0).WriteD(0).Zeros(8).WriteC(0).WriteC(0)
	for _, pair := range [][2]string{
		{"assaultKills", "assaultDeaths"},
		{"smgKills", "smgDeaths"},
		{"sniperKills", "sniperDeaths"},
		{"shotgunKills", "shotgunDeaths"},
		{"machinegunKills", "machinegunDeaths"},
		{"shieldKills", "shieldDeaths"},
	} {
		w.WriteD(uint32(weapon[pair[0]])).WriteD(uint32(weapon[pair[1]])).Zeros(24)
	}
	w.WriteC(0).WriteC(0).WriteC(0)

	qs := a.Quickjoins
	n := len(qs)
	if n > 3 {
		n = 3
	}
	w.WriteC(uint8(n))
	for i := 0; i < n; i++ {
		w.WriteC(uint8(qs[i].MapID)).WriteC(uint8(qs[i].Rule)).WriteC(uint8(qs[i].StageOptions)).WriteC(uint8(qs[i].Type))
	}
	w.Zeros(33).WriteC(0).WriteD(0).WriteC(0).WriteQ(0).WriteC(0)
	w.WriteB(QuestingInfo(d, a.Mission))
	w.WriteD(0).WriteD(0).WriteD(0).WriteD(0).Zeros(9)

	attendance := eventVisit != nil && shared.VisitEventEnabled(eventVisit, now) && a.Event != nil
	if attendance {
		w.WriteC(2)
		w.Zeros(468).WriteB(attendanceData(a, d, shop, eventVisit, now))
		w.WriteC(2)
		w.Zeros(9).WriteB(checkEventVisit(a, eventVisit, date, now))
	} else {
		w.WriteC(0).WriteC(0)
	}
	w.WriteD(0).WriteD(0)

	chars := a.Character.Characters
	eq := a.Equipment
	inv := a.Inventory
	redSlot, blueSlot := uint8(0), uint8(1)
	if len(chars) > 0 {
		if r := a.Character.GetCharacter(eq.CharaRedID); r != nil {
			redSlot = uint8(r.Slot)
		}
		if b := a.Character.GetCharacter(eq.CharaBlueID); b != nil {
			blueSlot = uint8(b.Slot)
		}
	}
	w.WriteC(redSlot).WriteC(blueSlot)
	w.WriteB(EquipmentDataChara(inv, eq.DinoItem)).
		WriteB(EquipmentDataChara(inv, eq.SprayID)).
		WriteB(EquipmentDataChara(inv, eq.NameCardID))
	w.WriteD(0).WriteD(0).WriteD(0).WriteC(0)
	w.WriteT(float32(shared.PointUp(d, a))).WriteT(float32(shared.ExpUp(d, a)))
	w.WriteC(0).WriteC(uint8(a.NickColor)).WriteD(uint32(a.Bonus.FakeRank)).WriteD(uint32(a.Bonus.FakeRank))
	if err := CSWriteU(w, a.Bonus.FakeNick, 66); err != nil {
		return nil, err
	}
	w.WriteH(uint16(a.Bonus.CrosshairColor)).WriteH(uint16(a.Bonus.MuzzleColor)).WriteC(uint8(a.Bonus.NickBorderColor))
	for _, s := range []shared.Stat{season, basic} {
		w.WriteD(uint32(s["matches"])).
			WriteD(uint32(s["matchWins"])).
			WriteD(uint32(s["matchLoses"])).
			WriteD(uint32(s["matchDraws"])).
			WriteD(uint32(s["killsCount"])).
			WriteD(uint32(s["headshotsCount"])).
			WriteD(uint32(s["deathsCount"])).
			WriteD(uint32(s["totalMatchesCount"])).
			WriteD(uint32(s["totalKillsCount"])).
			WriteD(uint32(s["escapesCount"])).
			WriteD(uint32(s["assistsCount"])).
			WriteD(uint32(s["mvpCount"]))
	}
	if err := WriteUserInfoBasic(w, a, clan, false); err != nil {
		return nil, err
	}
	age := uint8(42)
	if enableBlood {
		age = uint8(a.Age)
	}
	w.WriteC(age)
	return w.Bytes(), nil
}

// GetInvenInfoAck builds opcode 2319 (PROTOCOL_BASE_GET_INVEN_INFO_ACK).
func GetInvenInfoAck(items []*shared.ItemsModel, templateCount int) []byte {
	w := pb.NewWriter(64 + len(items)*13)
	w.WriteH(2319).WriteH(0).WriteD(0).WriteH(uint16(len(items)))
	for _, it := range items {
		w.WriteD(uint32(it.ObjectID)).WriteD(uint32(it.ID)).WriteC(uint8(it.Equip)).WriteD(it.Count)
	}
	w.WriteH(uint16(templateCount)).
		WriteH(uint16(len(items))).
		WriteH(uint16(len(items))).
		WriteH(uint16(len(items))).
		WriteH(0)
	return w.Bytes()
}

// GetOptionAck builds opcode 2321 (PROTOCOL_BASE_GET_OPTION_ACK).
func GetOptionAck(c *shared.PlayerConfig) []byte {
	w := pb.NewWriter(320)
	w.WriteH(2321).WriteH(0).WriteD(0).WriteH(uint16(c.Nations))
	for _, m := range []string{c.Macro5, c.Macro4, c.Macro3, c.Macro2, c.Macro1} {
		mlen := UTF16Len(m)
		w.WriteH(uint16(mlen))
		CSWriteN16(w, m, mlen)
	}
	w.WriteH(49).WriteB([]byte{0xda, 0x7f, 0x1b, 0x00}).WriteB(c.KeyboardKeys[:])
	w.WriteH(uint16(c.ShowBlood)).
		WriteC(uint8(c.Crosshair)).
		WriteC(uint8(c.HandPosition)).
		WriteD(uint32(c.Config)).
		WriteD(uint32(c.AudioEnable)).
		WriteH(0).
		WriteC(uint8(c.AudioSFX)).
		WriteC(uint8(c.AudioBGM)).
		WriteC(uint8(c.PointOfView)).
		WriteC(0).
		WriteC(uint8(c.Sensitivity)).
		WriteC(uint8(c.InvertMouse)).
		WriteH(0).
		WriteC(uint8(c.EnableInviteMsg)).
		WriteC(uint8(c.EnableWhisperMsg)).
		WriteD(uint32(c.Macro))
	return w.Bytes()
}

// CharaBlock builds the 18x8-byte equipment block of 2453 / 3082.
func CharaBlock(a *shared.Account, chara int) [18][]byte {
	var blocks [18][]byte
	for i := range blocks {
		blocks[i] = make([]byte, 8)
	}
	e := a.Equipment
	inv := a.Inventory
	ids := [][2]int{
		{0, e.WeaponPrimary}, {1, e.WeaponSecondary}, {2, e.WeaponMelee}, {3, e.WeaponExplosive}, {4, e.WeaponSpecial}, {8, chara},
		{9, e.PartHead}, {10, e.PartFace}, {11, e.PartJacket}, {12, e.PartPocket}, {13, e.PartGlove}, {14, e.PartBelt}, {15, e.PartHolster},
		{16, e.PartSkin}, {17, e.BeretItem},
	}
	for _, pair := range ids {
		blocks[pair[0]] = EquipmentDataChara(inv, pair[1])
	}
	return blocks
}

// GetCharaInfoAck builds opcode 2453 (PROTOCOL_BASE_GET_CHARA_INFO_ACK).
func GetCharaInfoAck(a *shared.Account) []byte {
	w := pb.NewWriter(256)
	w.WriteH(2453).WriteH(0).WriteH(uint16(len(a.Character.Characters)))
	for _, c := range a.Character.Characters {
		w.WriteC(uint8(c.Slot)).WriteC(20).WriteD(uint32(c.ID)).WriteD(uint32(c.ObjectID))
	}
	for _, b := range CharaBlock(a, a.Equipment.CharaRedID) {
		w.WriteB(b)
	}
	return w.Bytes()
}

// SeasonChangeAck builds opcode 8451 (PROTOCOL_SEASON_CHALLENGE_SEASON_CHANGE).
func SeasonChangeAck() []byte {
	return pb.NewWriter(8).WriteH(8451).WriteH(0).WriteC(1).Bytes()
}

// SeasonChallengeInfoAck builds opcode 8450 (PROTOCOL_SEASON_CHALLENGE_INFO_ACK).
func SeasonChallengeInfoAck(d *shared.DataStore, a *shared.Account) []byte {
	var user [21]byte
	var info [1665]byte
	var s *shared.BattlePassSeason
	var cards []shared.BattlePassCard
	if d != nil {
		d.Mu.RLock()
		s = d.ActiveSeason
		cards = append([]shared.BattlePassCard(nil), d.BPCards...)
		d.Mu.RUnlock()
	}
	if a != nil && s != nil && len(cards) > 0 {
		_, _ = a.Battlepass, s
		currentLvl, _ := d.BPLevelInfo(a.Battlepass.EarnedPoints)
		seasonID, err := strconv.Atoi(s.SeasonID)
		if err != nil || seasonID == 0 {
			seasonID = 1
		}
		sort.Slice(cards, func(i, j int) bool { return cards[i].Number < cards[j].Number })
		count := len(cards)
		if count > 100 {
			count = 100
		}
		binary.LittleEndian.PutUint32(user[0:4], uint32(seasonID))
		user[4] = uint8(currentLvl)
		binary.LittleEndian.PutUint32(user[5:9], uint32(a.Battlepass.EarnedPoints))
		nrm := a.Battlepass.BattlepassNormalLevel
		if nrm < 0 {
			nrm = 0
		} else if nrm > 255 {
			nrm = 255
		}
		prm := a.Battlepass.BattlepassPremiumLevel
		if prm < 0 {
			prm = 0
		} else if prm > 255 {
			prm = 255
		}
		user[9] = uint8(nrm)
		user[10] = uint8(prm)
		if a.Battlepass.HavePremium {
			user[11] = 1
		}

		binary.LittleEndian.PutUint32(info[0:4], uint32(seasonID))
		if s.SeasonEnabled == 1 {
			info[4] = 1
		} else {
			info[4] = 2
		}
		uName := utf16.Encode([]rune(s.Name))
		if len(uName) > 20 {
			uName = uName[:20]
		}
		for i, ch := range uName {
			if 5+i*2+1 >= 42 {
				break
			}
			binary.LittleEndian.PutUint16(info[5+i*2:7+i*2], ch)
		}
		info[47] = uint8(count)
		for i := 0; i < count; i++ {
			c := cards[i]
			off := 53 + 16*i
			req := int32(0)
			if i > 0 {
				req = int32(cards[i-1].RequiredExp)
			}
			binary.LittleEndian.PutUint32(info[off:off+4], uint32(req))
			if s.EnabledForFree {
				binary.LittleEndian.PutUint32(info[off+4:off+8], uint32(c.NormalCard))
			}
			if s.EnabledForPremium {
				binary.LittleEndian.PutUint32(info[off+8:off+12], uint32(c.PremiumCardA))
				binary.LittleEndian.PutUint32(info[off+12:off+16], uint32(c.PremiumCardB))
			}
		}
		binary.LittleEndian.PutUint16(info[1653:1655], 1)
		startD, _ := strconv.ParseUint(s.StartDate, 10, 32)
		endD, _ := strconv.ParseUint(s.EndDate, 10, 32)
		binary.LittleEndian.PutUint32(info[1657:1661], uint32(startD))
		binary.LittleEndian.PutUint32(info[1661:1665], uint32(endD))
	} else {
		log.Printf("[auth-go] SEASON_CHALLENGE_INFO_ACK: no active season/cards; sending empty.")
	}
	return pb.NewWriter(1700).WriteH(8450).WriteH(0).WriteB(user[:]).WriteB(info[:]).Bytes()
}

// AnnounceAck builds opcode 3079 (PROTOCOL_SERVER_MESSAGE_ANNOUNCE_ACK).
func AnnounceAck(message string) []byte {
	mlen := UTF16Len(message)
	w := pb.NewWriter(64 + mlen*2)
	w.WriteH(3079).WriteH(0).WriteD(0).WriteH(uint16(mlen))
	CSWriteN16(w, message, mlen)
	w.WriteD(2)
	return w.Bytes()
}
