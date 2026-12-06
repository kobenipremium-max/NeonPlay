package game

import (
	"bytes"
	"context"
	"encoding/hex"
	"encoding/json"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"pb-go/internal/auth"
	"pb-go/internal/config"
	"pb-go/internal/proto/pb"
	"pb-go/internal/shared"
)

type metaVectorDoc struct {
	DB struct {
		Account struct {
			PlayerID   int64  `json:"player_id,string"`
			Username   string `json:"username"`
			Nickname   string `json:"nickname"`
			Gold       int    `json:"gold,string"`
			Cash       int    `json:"cash,string"`
			Tags       int    `json:"tags,string"`
			Rank       int    `json:"rank,string"`
			Experience int    `json:"experience,string"`
		} `json:"account"`
		Equipments struct {
			WeaponPrimary   int `json:"weapon_primary,string"`
			WeaponSecondary int `json:"weapon_secondary,string"`
			WeaponMelee     int `json:"weapon_melee,string"`
			WeaponExplosive int `json:"weapon_explosive,string"`
			WeaponSpecial   int `json:"weapon_special,string"`
			CharaRedSide    int `json:"chara_red_side,string"`
			CharaBlueSide   int `json:"chara_blue_side,string"`
			DinoItemChara   int `json:"dino_item_chara,string"`
		} `json:"equipments"`
		Characters []struct {
			ObjectID int64 `json:"object_id,string"`
			ID       int   `json:"id,string"`
			Slot     int   `json:"slot,string"`
		} `json:"characters"`
		Items []struct {
			ObjectID int64  `json:"object_id,string"`
			ID       int    `json:"id,string"`
			Count    uint32 `json:"count,string"`
			Equip    int    `json:"equip,string"`
		} `json:"items"`
		Wallet0 struct {
			Cash int `json:"cash"`
			Gold int `json:"gold"`
			Tags int `json:"tags"`
		} `json:"wallet0"`
	} `json:"db"`
	Vectors []struct {
		Conn string `json:"conn"`
		Op   int    `json:"op"`
		Hex  string `json:"hex"`
		Step string `json:"step"`
	} `json:"vectors"`
}

func loadMetaDoc(t *testing.T) metaVectorDoc {
	t.Helper()
	p := filepath.Join("..", "..", "..", "PBLabs", "src", "net", "test", "meta-vectors.json")
	b, err := os.ReadFile(p)
	if err != nil {
		t.Fatalf("read meta-vectors.json: %v", err)
	}
	var doc metaVectorDoc
	if err := json.Unmarshal(b, &doc); err != nil {
		t.Fatalf("unmarshal meta-vectors.json: %v", err)
	}
	return doc
}

func findVectorBytes(t *testing.T, doc metaVectorDoc, conn, step string, op int) []byte {
	t.Helper()
	for _, v := range doc.Vectors {
		if v.Conn == conn && v.Step == step && v.Op == op {
			b, err := hex.DecodeString(strings.TrimSpace(v.Hex))
			if err != nil {
				t.Fatalf("decode hex op %d: %v", op, err)
			}
			if len(b) >= 2 && b[len(b)-1] == 0 && b[len(b)-2] == 0 {
				b = b[:len(b)-2]
			}
			return b
		}
	}
	t.Fatalf("vector %s/%s/%d not found", conn, step, op)
	return nil
}

func accountFromMetaDoc(doc metaVectorDoc) *shared.Account {
	now := time.Date(2026, 1, 1, 0, 0, 0, 0, time.UTC)
	a := shared.NewAccount(now)
	a.PlayerID = doc.DB.Account.PlayerID
	a.Username = doc.DB.Account.Username
	a.Nickname = doc.DB.Account.Nickname
	a.Gold = doc.DB.Wallet0.Gold
	a.Cash = doc.DB.Wallet0.Cash
	a.Tags = doc.DB.Wallet0.Tags
	a.Bonus.CrosshairColor = 0
	a.Rank = doc.DB.Account.Rank
	a.Exp = doc.DB.Account.Experience
	a.Equipment.WeaponPrimary = doc.DB.Equipments.WeaponPrimary
	a.Equipment.WeaponSecondary = doc.DB.Equipments.WeaponSecondary
	a.Equipment.WeaponMelee = doc.DB.Equipments.WeaponMelee
	a.Equipment.WeaponExplosive = doc.DB.Equipments.WeaponExplosive
	a.Equipment.WeaponSpecial = doc.DB.Equipments.WeaponSpecial
	a.Equipment.CharaRedID = doc.DB.Equipments.CharaRedSide
	a.Equipment.CharaBlueID = doc.DB.Equipments.CharaBlueSide
	a.Equipment.DinoItem = doc.DB.Equipments.DinoItemChara
	for _, ch := range doc.DB.Characters {
		a.Character.Characters = append(a.Character.Characters, &shared.CharacterModel{
			ID: ch.ID, Slot: ch.Slot, ObjectID: ch.ObjectID, CreateDate: 1,
		})
	}
	for _, it := range doc.DB.Items {
		m := shared.NewItemsModel(it.ID, "", it.Equip, it.Count)
		m.ObjectID = it.ObjectID
		a.Inventory.Items = append(a.Inventory.Items, m)
	}
	for _, id := range []int{doc.DB.Equipments.WeaponPrimary, doc.DB.Equipments.WeaponSecondary, doc.DB.Equipments.WeaponMelee, doc.DB.Equipments.WeaponExplosive, doc.DB.Equipments.WeaponSpecial, doc.DB.Equipments.CharaRedSide, doc.DB.Equipments.CharaBlueSide, doc.DB.Equipments.DinoItemChara} {
		if id > 0 && a.Inventory.GetItem(id) == nil {
			m := shared.NewItemsModel(id, "", 3, 1)
			m.ObjectID = 0x40000000 | int64(id)
			a.Inventory.Items = append(a.Inventory.Items, m)
		}
	}
	return a
}

func TestMetaVectorsGameLoginParity(t *testing.T) {
	doc := loadMetaDoc(t)
	a := accountFromMetaDoc(doc)
	clan := shared.DefaultClanModel()

	if got, want := UserEnterAck(0), findVectorBytes(t, doc, "game-A", "login", 2331); !bytes.Equal(got, want) {
		t.Fatalf("2331 UserEnterAck mismatch:\ngot:  %x\nwant: %x", got, want)
	}
	if got, want := MyInfoBasicAck(a, clan), findVectorBytes(t, doc, "game-A", "login", 2371); !bytes.Equal(got, want) {
		t.Fatalf("2371 MyInfoBasicAck mismatch:\ngot:  %x\nwant: %x", got, want)
	}
	if got, want := InvItemDataAck(a), findVectorBytes(t, doc, "game-A", "login", 2395); !bytes.Equal(got, want) {
		t.Fatalf("2395 InvItemDataAck mismatch:\ngot:  %x\nwant: %x", got, want)
	}
	if got, want := auth.PointCashAck(0, a.Cash, a.Gold, a.Tags), findVectorBytes(t, doc, "game-A", "login", 1061); !bytes.Equal(got, want) {
		t.Fatalf("1061 PointCashAck mismatch:\ngot:  %x\nwant: %x", got, want)
	}
	if got, want := MyInfoRecordAck(a), findVectorBytes(t, doc, "game-A", "login", 2369); !bytes.Equal(got, want) {
		t.Fatalf("2369 MyInfoRecordAck mismatch:\ngot:  %x\nwant: %x", got, want)
	}
	if got, want := auth.GetCharaInfoAck(a), findVectorBytes(t, doc, "game-A", "relog", 2453); !bytes.Equal(got, want) {
		t.Fatalf("2453 GetCharaInfoAck (relog) mismatch:\ngot:  %x\nwant: %x", got, want)
	}
	if got, want := ChangeInventoryAck(a), findVectorBytes(t, doc, "game-A", "relog", 3082); !bytes.Equal(got, want) {
		t.Fatalf("3082 ChangeInventoryAck (relog) mismatch:\ngot:  %x\nwant: %x", got, want)
	}
	if got, want := ChangeEquipAck(), findVectorBytes(t, doc, "game-A", "equip", 6150); !bytes.Equal(got, want) {
		t.Fatalf("6150 ChangeEquipAck mismatch:\ngot:  %x\nwant: %x", got, want)
	}
}

func TestEnforceRoomWeapons(t *testing.T) {
	pairs := [5]int{103004, 202022, 301012, 407001, 508002}
	got := EnforceRoomWeapons(pairs, nil, 0x1ff, KnuckleStage)
	want := [5]int{0, 0, BarefistID, 0, 508002}
	if got != want {
		t.Fatalf("knuckle mismatch: got %v want %v", got, want)
	}
	gotAll := EnforceRoomWeapons(pairs, nil, 0x1ff, 0)
	if gotAll != pairs {
		t.Fatalf("all-allowed mismatch: got %v want %v", gotAll, pairs)
	}
}

func TestChatFilterAndTokenize(t *testing.T) {
	cf := NewChatFilter()
	cf.Set([]string{"badword", "palavrão"})
	out := cf.FilterText("hello BADWORD test")
	if strings.Contains(strings.ToLower(out), "badword") {
		t.Fatalf("expected badword censored, got %q", out)
	}
	toks := Tokenize("one two, three!")
	if len(toks) < 3 {
		t.Fatalf("expected >=3 tokens, got %d", len(toks))
	}
}

func TestChannelAndRoomBasics(t *testing.T) {
	ch := &ChannelModel{ID: 1, ServerID: 1, MaxRooms: 10}
	rm := NewRoomModel(ch.NextFreeRoomIDLocked(), ch, nil, nil)
	rm.Name = "BotMatch"
	rm.Stage = 0
	rm.RoomType = RoomCondDeathMatch
	rm.AICount = 4
	ch.Mu.Lock()
	ch.AddRoomLocked(rm)
	ch.Mu.Unlock()

	if ch.GetRoom(rm.RoomID) != rm {
		t.Fatalf("expected room lookup to return created room")
	}
	ch.RemoveRoom(rm.RoomID)
	if ch.GetRoom(rm.RoomID) != nil {
		t.Fatalf("expected room removed")
	}
}

type noopSvc struct{}

func (noopSvc) GetAccount(int64) *shared.Account { return nil }
func (noopSvc) Send(*shared.Account, []byte)     {}
func (noopSvc) UpdateStatus(*shared.Account)     {}

func TestCreateRoomLockOrderNoDeadlock(t *testing.T) {
	ch := &ChannelModel{ID: 0, ServerID: 1, MaxRooms: 10}
	p := shared.NewAccount(time.Now())
	p.PlayerID = 123
	p.Nickname = "tester"
	ch.AddToLobby(p)

	ch.Mu.Lock()
	roomID := ch.NextFreeRoomIDLocked()
	rm := NewRoomModel(roomID, ch, noopSvc{}, nil)
	ch.AddRoomLocked(rm)
	ch.Mu.Unlock()

	if slot := rm.AddPlayer(p, -1); slot < 0 {
		ch.RemoveRoom(rm.RoomID)
		t.Fatalf("expected AddPlayer slot >= 0, got %d", slot)
	}
	if got := len(ch.LobbySnapshot()); got != 0 {
		t.Fatalf("expected player removed from lobby, still %d", got)
	}
}

func TestCreateRoomRetryReplaysCommittedRoom(t *testing.T) {
	mgr := NewManager(context.Background(), &config.Config{}, nil, nil, nil, nil, nil, nil, nil)
	ch := &ChannelModel{ID: 0, ServerID: 1, MaxRooms: 10}
	mgr.channels[1] = []*ChannelModel{ch}
	p := shared.NewAccount(time.Now())
	p.PlayerID, p.Nickname, p.ServerID, p.ChannelID = 123, "tester", 1, 0
	p.Touch("createRoom", time.Now().Add(-5*time.Second))
	ch.AddToLobby(p)
	var packets [][]byte
	client := &GameClient{Mgr: mgr, Player: p, sendHook: func(b []byte) { packets = append(packets, b) }}
	body := pb.NewWriter(256).WriteD(0).WriteU("Retry room", 46).
		WriteC(4).WriteC(0).WriteC(1).WriteC(4).WriteC(RoomStateREADY).WriteC(0).
		WriteC(16).WriteC(0).WriteH(15).Zeros(12).WriteU("", 66).
		WriteD(0x63).WriteC(0).WriteC(0).WriteH(0).Zeros(24).WriteC(1).
		Zeros(7).WriteS("", 4).Zeros(71).Bytes()
	client.handleCreateRoom(pb.NewReader(body))
	if len(packets) != 1 || len(packets[0]) <= 6 || len(ch.RoomsSnapshot()) != 1 {
		t.Fatal("create did not commit one room and acknowledge it")
	}
	first := packets[0]
	packets = nil // the first successful acknowledgement never reached the client
	client.handleCreateRoom(pb.NewReader(body))
	if len(packets) != 2 || !bytes.Equal(first, packets[0]) || len(ch.RoomsSnapshot()) != 1 {
		t.Fatal("retry did not return the original room and its roster")
	}
	other := append([]byte(nil), body...)
	other[4] = 'X'
	packets = nil
	client.handleCreateRoom(pb.NewReader(other))
	if len(packets) != 1 || len(packets[0]) != 6 || len(ch.RoomsSnapshot()) != 1 {
		t.Fatal("a different request in the room must be explicitly declined")
	}
}

func TestRespawnPacketReadLayout(t *testing.T) {
	w := pb.NewWriter(200)
	for i := 0; i < 7; i++ {
		w.WriteD(uint32(100000 + i)).WriteD(0)
	}
	w.WriteD(0).WriteD(0)
	for i := 0; i < 10; i++ {
		w.WriteD(uint32(200000 + i)).WriteD(0)
	}
	w.WriteH(15)
	w.WriteD(300001).WriteD(0)

	r := pb.NewReader(w.Bytes())
	f := make([]int, 0, 16)
	for i := 0; i < 7; i++ {
		id, err := r.ReadD()
		if err != nil {
			t.Fatal(err)
		}
		_, _ = r.ReadD()
		if i < 5 {
			f = append(f, int(id))
		}
	}
	_, _ = r.ReadD()
	_, _ = r.ReadD()
	for i := 0; i < 10; i++ {
		id, err := r.ReadD()
		if err != nil {
			t.Fatal(err)
		}
		_, _ = r.ReadD()
		f = append(f, int(id))
	}
	wflags, err := r.ReadH()
	if err != nil || wflags != 15 {
		t.Fatalf("wflags=%d err=%v", wflags, err)
	}
	lastID, err := r.ReadD()
	if err != nil || lastID != 300001 {
		t.Fatalf("lastID=%d err=%v", lastID, err)
	}
	_, _ = r.ReadD()
	f = append(f, int(lastID))
	if len(f) != 16 {
		t.Fatalf("expected 16 items, got %d", len(f))
	}
}

type capSvc struct {
	accs map[int64]*shared.Account
	sent map[int64][][]byte
}

func (s *capSvc) GetAccount(pid int64) *shared.Account { return s.accs[pid] }
func (s *capSvc) UpdateStatus(*shared.Account)         {}
func (s *capSvc) Send(a *shared.Account, b []byte) {
	if a != nil {
		s.sent[a.PlayerID] = append(s.sent[a.PlayerID], b)
	}
}

func TestTimerSyncEndsBotMatchAndAwards100xExpRankUp(t *testing.T) {
	cfg := &config.Config{}
	p := shared.NewAccount(time.Now())
	p.PlayerID = 777
	p.Nickname = "tester"
	p.Rank = 0
	p.Exp = 0
	p.Gold = 0
	svc := &capSvc{
		accs: map[int64]*shared.Account{777: p},
		sent: make(map[int64][][]byte),
	}
	mgr := &Manager{
		Cfg:   cfg,
		Ranks: map[int]PlayerRankInfo{0: {ID: 0, OnNextLevel: 5000, OnGoldUp: 1000, OnAllExp: 0}},
	}
	ch := &ChannelModel{ID: 0, ServerID: 1, MaxRooms: 10}

	ch.Mu.Lock()
	rm := NewRoomModel(1, ch, svc, nil)
	rm.RoomType = RoomCondDeathMatch
	rm.Stage = 2
	rm.AICount = 8
	rm.BattleStart = time.Now().UnixMilli() // still ~600s left on server clock
	rm.State = RoomStateBATTLE
	ch.AddRoomLocked(rm)
	ch.Mu.Unlock()

	if slot := rm.AddPlayer(p, 0); slot != 0 {
		t.Fatalf("expected slot 0, got %d", slot)
	}
	rm.Slots[0].State = SlotStateBATTLE
	rm.Slots[0].AllKills = 2

	cl := &GameClient{Mgr: mgr, Player: p}
	pkt := pb.NewWriter(16).WriteD(0).WriteT(0).WriteC(1).WriteC(5).WriteC(0).WriteH(20).Bytes()
	cl.handleTimerSync(pb.NewReader(pkt))

	if rm.State != RoomStateREADY {
		t.Fatalf("expected RoomStateREADY after leader TIMERSYNC(0), got %d", rm.State)
	}
	wantExp := (150 + 2*20 + 100) * MatchExpMultiplier
	if p.Exp != wantExp {
		t.Fatalf("expected Exp=%d (25x), got %d", wantExp, p.Exp)
	}
	wantGold := (200+2*25+150)*MatchGoldMultiplier + 1000
	if p.Gold != wantGold {
		t.Fatalf("expected Gold=%d (25x + rank-up 1000), got %d", wantGold, p.Gold)
	}
	if p.Rank != 1 {
		t.Fatalf("expected Rank=1 after rank-up, got %d", p.Rank)
	}
	var got5155, got5140, got2343, got2371, got1061 bool
	for _, b := range svc.sent[p.PlayerID] {
		if len(b) < 2 {
			continue
		}
		op := int(b[0]) | (int(b[1]) << 8)
		switch op {
		case 5155:
			got5155 = true
		case 5140:
			got5140 = true
			if len(b) < 4+1+378+4 {
				t.Fatalf("5140 EndBattleAck missing 378B result table: len=%d", len(b))
			}
		case 2343:
			got2343 = true
		case 2371:
			got2371 = true
		case 1061:
			got1061 = true
		}
	}
	if !got5155 || !got5140 || !got2343 || !got2371 || !got1061 {
		t.Fatalf("missing packets after match end: 5155=%v 5140=%v 2343=%v 2371=%v 1061=%v",
			got5155, got5140, got2343, got2371, got1061)
	}
}

func TestLiveMatchesNoDeadlock(t *testing.T) {
	p1 := shared.NewAccount(time.Now())
	p1.PlayerID = 101
	p1.Nickname = "Alpha"
	p2 := shared.NewAccount(time.Now())
	p2.PlayerID = 102
	p2.Nickname = "Bravo"

	ch := &ChannelModel{ID: 0, ServerID: 1, MaxRooms: 10}
	rmPlay := NewRoomModel(1, ch, noopSvc{}, nil)
	rmPlay.Name = "Room Live"
	rmPlay.MapID = 5
	rmPlay.RoomType = RoomCondDeathMatch
	rmPlay.State = RoomStateBATTLE
	rmPlay.FrKills = 12
	rmPlay.CtKills = 9
	rmPlay.CountMaxSlots = 16
	rmPlay.AddPlayer(p1, 0)

	rmWait := NewRoomModel(2, ch, noopSvc{}, nil)
	rmWait.Name = "Room Waiting"
	rmWait.MapID = 1
	rmWait.RoomType = RoomCondBomb
	rmWait.State = RoomStateREADY
	rmWait.CountMaxSlots = 10
	rmWait.AddPlayer(p2, 0)

	ch.Mu.Lock()
	ch.AddRoomLocked(rmPlay)
	ch.AddRoomLocked(rmWait)
	ch.Mu.Unlock()

	mgr := &Manager{
		channels: map[int][]*ChannelModel{1: {ch}},
		clients:  map[int64]*GameClient{101: {}, 102: {}},
	}

	matches, online := mgr.LiveMatches()
	if online != 2 {
		t.Fatalf("expected online=2, got %d", online)
	}
	if len(matches) != 2 {
		t.Fatalf("expected 2 live matches, got %d", len(matches))
	}
	if matches[0].State != "playing" || matches[0].RoomKey == "" || matches[0].RedScore != 12 {
		t.Fatalf("unexpected first match: %+v", matches[0])
	}
	if matches[1].State != "waiting" || matches[1].Mode != "Bomb Mission" {
		t.Fatalf("unexpected second match: %+v", matches[1])
	}
}

func TestHandleEquipItem1050DurableWeapon(t *testing.T) {
	now := time.Now()
	p := shared.NewAccount(now)
	p.PlayerID = 42
	it := shared.NewItemsModel(103063, "AUG A3 E-Sport", 1, 30*86400)
	it.ObjectID = 9001
	p.Inventory.Items = append(p.Inventory.Items, it)

	var sent [][]byte
	cl := &GameClient{
		Mgr:      &Manager{Cfg: &config.Config{}},
		Player:   p,
		sendHook: func(b []byte) { sent = append(sent, b) },
	}
	req := pb.NewWriter(8).WriteD(uint32(it.ObjectID)).WriteC(0).Bytes()
	cl.handleEquipItem(pb.NewReader(req))

	if it.Equip != 2 || it.Count == 0 {
		t.Fatalf("expected item activated (equip=2, count=yyMMddHHmm), got equip=%d count=%d", it.Equip, it.Count)
	}

	var got1051, got6150 bool
	for _, pkt := range sent {
		if len(pkt) < 2 {
			continue
		}
		op := int(pkt[0]) | (int(pkt[1]) << 8)
		r := pb.NewReader(pkt[2:])
		switch op {
		case 1051:
			got1051 = true
			code, err := r.ReadD()
			if err != nil || code != 1 {
				t.Fatalf("1051 bad code=%d err=%v", code, err)
			}
			_, _ = r.ReadD() // now
			objID, _ := r.ReadD()
			itemID, _ := r.ReadD()
			equip, _ := r.ReadC()
			count, _ := r.ReadD()
			if int64(objID) != it.ObjectID || int(itemID) != 103063 || equip != 2 || count != it.Count {
				t.Fatalf("1051 mismatch: obj=%d item=%d equip=%d count=%d", objID, itemID, equip, count)
			}
		case 6150:
			got6150 = true
			errCode, err := r.ReadD()
			if err != nil || errCode != 0 {
				t.Fatalf("6150 bad err=%d readErr=%v", errCode, err)
			}
		}
	}
	if !got1051 || !got6150 {
		t.Fatalf("expected both 1051 and 6150 acks, got 1051=%v 6150=%v", got1051, got6150)
	}
}

func TestHandleEquipItem1050UnlistedGachaponFallback(t *testing.T) {
	now := time.Now()
	p := shared.NewAccount(now)
	p.PlayerID = 43
	p.Gold = 1000
	it := shared.NewItemsModel(1800550, "Barrett M82A1 GACHAPON", 1, 5)
	it.Category = shared.ItemCatCoupon
	it.ObjectID = 9002
	p.Inventory.Items = append(p.Inventory.Items, it)

	var sent [][]byte
	cl := &GameClient{
		Mgr:      &Manager{Cfg: &config.Config{}, Data: shared.NewDataStore()},
		Player:   p,
		sendHook: func(b []byte) { sent = append(sent, b) },
	}
	req := pb.NewWriter(8).WriteD(uint32(it.ObjectID)).WriteC(0).Bytes()
	cl.handleEquipItem(pb.NewReader(req))

	if it.Count != 4 {
		t.Fatalf("expected gachapon count decremented from 5 to 4, got %d", it.Count)
	}
	var got1051, got1067 bool
	for _, pkt := range sent {
		if len(pkt) < 2 {
			continue
		}
		op := int(pkt[0]) | (int(pkt[1]) << 8)
		r := pb.NewReader(pkt[2:])
		switch op {
		case 1051:
			got1051 = true
			code, err := r.ReadD()
			if err != nil || code != 1 {
				t.Fatalf("1051 expected code=1, got code=0x%x err=%v", code, err)
			}
		case 1067:
			got1067 = true
		}
	}
	if !got1051 || !got1067 || p.Gold <= 1000 {
		t.Fatalf("expected 1051 ok, 1067 capsuleAck, and gold > 1000, got 1051=%v 1067=%v gold=%d", got1051, got1067, p.Gold)
	}
}

func TestHandleChangeRoomInfoUpdatesMapAndSeed(t *testing.T) {
	now := time.Now()
	leader := shared.NewAccount(now)
	leader.PlayerID = 10
	leader.Nickname = "Leader"
	guest := shared.NewAccount(now)
	guest.PlayerID = 11
	guest.Nickname = "Guest"

	svc := &capSvc{
		accs: map[int64]*shared.Account{10: leader, 11: guest},
		sent: make(map[int64][][]byte),
	}
	ch := &ChannelModel{ID: 0, ServerID: 1, MaxRooms: 10}
	rm := NewRoomModel(1, ch, svc, nil)
	rm.Name = "Latihan"
	rm.MapID = 4
	rm.Rule = 0
	rm.Stage = 2
	rm.RoomType = RoomCondDeathMatch
	rm.WeaponsFlag = 0x1ff
	rm.CountMaxSlots = 16
	rm.GenerateSeed()

	rm.AddPlayer(leader, 0)
	leader.SlotID = 0
	rm.Leader = 0

	rm.AddPlayer(guest, 1)
	guest.SlotID = 1
	rm.Slots[1].State = SlotStateREADY

	w := pb.NewWriter(260)
	w.WriteD(uint32(rm.RoomID))
	_ = auth.CSWriteU(w, "Latihan Baru", 46)
	w.WriteC(5).WriteC(0).WriteC(2).WriteC(uint8(RoomCondDeathMatch))
	w.WriteC(uint8(RoomStateREADY)).WriteC(2).WriteC(16).WriteC(0)
	w.WriteH(0x1ff).WriteD(0).WriteH(0).WriteD(0).WriteH(0)
	_ = auth.CSWriteU(w, leader.Nickname, 66)
	w.WriteD(0x42).WriteC(0).WriteC(0).WriteH(1)
	w.Zeros(24).WriteC(5).Zeros(4).WriteC(0).WriteH(0)
	w.WriteC(6).WriteC(3)

	cl := &GameClient{Player: leader}
	cl.handleChangeRoomInfo(pb.NewReader(w.Bytes()))

	if rm.MapID != 5 {
		t.Fatalf("expected MapID=5, got %d", rm.MapID)
	}
	if int((rm.Seed>>20)&0xff) != 5 {
		t.Fatalf("expected Seed to reflect MapID=5, got %#x", rm.Seed)
	}
	if rm.AICount != 6 || rm.AILevel != 3 {
		t.Fatalf("expected AICount=6 AILevel=3, got %d/%d", rm.AICount, rm.AILevel)
	}
	if rm.BalanceType != 1 {
		t.Fatalf("expected BalanceType=1, got %d", rm.BalanceType)
	}
	if rm.Slots[1].State != SlotStateNORMAL {
		t.Fatalf("expected guest ready reset to NORMAL after map change, got %d", rm.Slots[1].State)
	}
}

func TestRankUpFromExpUnlocksTitle(t *testing.T) {
	p := shared.NewAccount(time.Now())
	p.PlayerID = 901
	p.Rank = 0
	p.Exp = 0
	p.Ribbon = 1
	p.Title = shared.NewPlayerTitles()

	mgr := &Manager{
		Cfg: &config.Config{},
		Ranks: map[int]PlayerRankInfo{
			0: {ID: 0, OnNextLevel: 2000, OnGoldUp: 0, OnAllExp: 0},
			1: {ID: 1, OnNextLevel: 3000, OnGoldUp: 1000, OnAllExp: 2000},
		},
	}
	cl := &GameClient{Mgr: mgr, Player: p}

	// Title #1 requires Rank >= 1 and Ribbon >= 1.
	cl.handleTitleChange(pb.NewReader([]byte{1}))
	if (p.Title.Flags & (uint64(1) << 1)) != 0 {
		t.Fatalf("expected Title #1 to remain locked while Rank=0")
	}

	// Earn EXP >= 2000 and run ApplyRankUpsLocked.
	p.Mu.Lock()
	p.Exp = 2500
	pkts, _, changed := mgr.ApplyRankUpsLocked(context.Background(), p, time.Now())
	p.Mu.Unlock()
	if !changed || p.Rank != 1 || len(pkts) != 1 {
		t.Fatalf("expected Rank=1 and 1 rank-up packet, got rank=%d pkts=%d changed=%v", p.Rank, len(pkts), changed)
	}
	if op := int(pkts[0][0]) | (int(pkts[0][1]) << 8); op != 2343 {
		t.Fatalf("expected opcode 2343 in rank-up packet, got %d", op)
	}

	// Now Title #1 should unlock cleanly.
	cl.handleTitleChange(pb.NewReader([]byte{1}))
	if (p.Title.Flags & (uint64(1) << 1)) == 0 {
		t.Fatalf("expected Title #1 to unlock once Rank >= 1")
	}
}

func TestMatchExpLockedAt25x(t *testing.T) {
	cfg := &config.Config{}
	p := shared.NewAccount(time.Now())
	p.PlayerID = 902
	p.Nickname = "Exp25Tester"
	p.CafePC = 2
	p.Bonus = &shared.PlayerBonus{Bonuses: 1 | 2 | 4 | 8 | 256}
	p.Inventory = &shared.PlayerInventory{
		Items: []*shared.ItemsModel{
			shared.NewItemsModel(1800010, "EXP 100%", shared.ItemEquipPermanent, 1),
		},
	}

	svc := &capSvc{
		accs: map[int64]*shared.Account{p.PlayerID: p},
		sent: make(map[int64][][]byte),
	}
	mgr := &Manager{Cfg: cfg}
	ch := &ChannelModel{ID: 0, ServerID: 1, MaxRooms: 10}
	ch.Mu.Lock()
	rm := NewRoomModel(2, ch, svc, nil)
	rm.RoomType = RoomCondDeathMatch
	rm.Stage = 2
	rm.BattleStart = time.Now().UnixMilli()
	rm.State = RoomStateBATTLE
	ch.AddRoomLocked(rm)
	ch.Mu.Unlock()

	rm.AddPlayer(p, 0)
	rm.Slots[0].State = SlotStateBATTLE
	rm.Slots[0].AllKills = 3
	rm.Slots[0].EarnedEXP = 10

	EndBattleWithWinner(mgr, rm, TeamFR)

	wantExp := (150 + 3*20 + 10 + 100) * 25
	if p.Exp != wantExp {
		t.Fatalf("expected strict 25x Exp=%d even with CafePC=2 and boosts, got %d", wantExp, p.Exp)
	}
}

func TestBroadcastShopLivePushesCatalogToHumansOnly(t *testing.T) {
	now := time.Date(2026, 12, 5, 0, 0, 0, 0, time.UTC)
	cfg := &config.Config{}
	shop := shared.NewShopStore()
	ak := shared.NewGoodsItem()
	ak.ID = 10300401
	ak.PriceGold = 2500
	ak.PriceCash = 500
	ak.AuthType = 2
	ak.BuyType2 = 1
	ak.BuyType3 = 1
	ak.Item = shared.NewItemsModel(103004, "K-2", shared.ItemEquipDurable, 259200)
	shop.All = []*shared.GoodsItem{ak}
	shop.Buyable = []*shared.GoodsItem{ak}
	shop.CatalogVersion = 777
	shop.PackedItems = shared.ZlibCompress([]byte{1, 2, 3})
	shop.PackedGoods = shared.ZlibCompress([]byte{4, 5, 6})
	shop.PackedMt1 = shared.ZlibCompress([]byte{7, 8, 9})
	shop.PackedMt2 = shared.ZlibCompress([]byte{7, 8, 9})

	human := shared.NewAccount(now)
	human.PlayerID = 101
	human.LoadedShop = false

	bot := shared.NewAccount(now)
	bot.PlayerID = 202
	bot.IsBotSim = true

	var humanPkts, botPkts [][]byte
	clHuman := &GameClient{Player: human, sendHook: func(b []byte) { humanPkts = append(humanPkts, b) }}
	clBot := &GameClient{Player: bot, sendHook: func(b []byte) { botPkts = append(botPkts, b) }}

	mgr := &Manager{
		Cfg:  cfg,
		Shop: shop,
		clients: map[int64]*GameClient{
			human.PlayerID: clHuman,
			bot.PlayerID:   clBot,
		},
	}

	goods, items, notified := mgr.BroadcastShopLive()
	if goods != 1 || items != 1 || notified != 1 {
		t.Fatalf("BroadcastShopLive = (%d, %d, %d), want (1, 1, 1)", goods, items, notified)
	}
	if len(botPkts) != 0 {
		t.Fatalf("expected 0 packets sent to bot, got %d", len(botPkts))
	}
	if !human.LoadedShop || human.ShopCatalogVer != 777 {
		t.Fatalf("human shop version mismatch: loaded=%v ver=%d", human.LoadedShop, human.ShopCatalogVer)
	}
	ops := make(map[uint16]bool)
	for _, pkt := range humanPkts {
		if len(pkt) >= 2 {
			ops[uint16(pkt[0])|(uint16(pkt[1])<<8)] = true
		}
	}
	for _, wantOp := range []uint16{1039, 1037, 1042, 1041, 1106, 1030} {
		if !ops[wantOp] {
			t.Fatalf("expected opcode %d in BroadcastShopLive packets, got %v", wantOp, ops)
		}
	}
}
