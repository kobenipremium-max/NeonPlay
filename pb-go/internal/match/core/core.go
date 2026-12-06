package core

import (
	"crypto/rand"
	"encoding/binary"
	"fmt"
	"math"
	mrand "math/rand"
	"time"

	"pb-go/internal/proto/matchudp"
)

var protocolConnect = func() []byte {
	w := matchudp.NewWriter(14)
	w.WriteC(66).WriteC(0).WriteT(0).WriteC(0).WriteH(14).WriteD(0).WriteC(8)
	return w.Bytes()
}()

func vecOf(h Half3) [3]float32 {
	return [3]float32{matchudp.FromHalf(h.X), matchudp.FromHalf(h.Y), matchudp.FromHalf(h.Z)}
}

func half3Of(x, y, z float32) Half3 {
	return Half3{X: matchudp.ToHalf(x), Y: matchudp.ToHalf(y), Z: matchudp.ToHalf(z)}
}

func halfSub(a, b Half3) Half3 {
	p, q := vecOf(a), vecOf(b)
	return half3Of(p[0]-q[0], p[1]-q[1], p[2]-q[2])
}

func dist3(a, b [3]float32) float64 {
	dx := float64(a[0] - b[0])
	dy := float64(a[1] - b[1])
	dz := float64(a[2] - b[2])
	return math.Sqrt(dx*dx + dy*dy + dz*dz)
}

func hasFlag(v, f uint32) bool { return (v & f) == f }

// IDStatics mirrors ComDiv.GetIdStatics.
func IDStatics(id, typ int) int {
	switch typ {
	case 1:
		return id / 100000
	case 2:
		return (id % 100000) / 1000
	case 3:
		return id % 1000
	case 4:
		return (id % 10000000) / 100000
	case 5:
		return id / 1000
	default:
		return 0
	}
}

func itemClassified(cls int) int {
	switch cls {
	case 1, 15, 23:
		return 3
	case 2, 13, 14:
		return 2
	case 3, 4, 18, 5, 6, 35, 10:
		return 1
	case 7:
		return 4
	case 8:
		return 5
	default:
		return 0
	}
}

func roomInfo(uid uint32, typ int) int {
	switch typ {
	case 0:
		return int(uid & 0xfff)
	case 1:
		return int((uid >> 12) & 0xff)
	case 2:
		return int((uid >> 20) & 0xfff)
	default:
		return 0
	}
}

// syncReader mirrors SyncClientPacket: reads past the end return 0 / empty.
type syncReader struct {
	d   []byte
	pos int
}

func (r *syncReader) remaining() int { return len(r.d) - r.pos }
func (r *syncReader) can(n int) bool { return r.remaining() >= n }
func (r *syncReader) c() uint8 {
	if !r.can(1) {
		return 0
	}
	v := r.d[r.pos]
	r.pos++
	return v
}
func (r *syncReader) h() int16 {
	if !r.can(2) {
		return 0
	}
	v := int16(binary.LittleEndian.Uint16(r.d[r.pos : r.pos+2]))
	r.pos += 2
	return v
}
func (r *syncReader) uh() uint16 {
	if !r.can(2) {
		return 0
	}
	v := binary.LittleEndian.Uint16(r.d[r.pos : r.pos+2])
	r.pos += 2
	return v
}
func (r *syncReader) uhEx() (uint16, bool) {
	if !r.can(2) {
		return 0, false
	}
	return r.uh(), true
}
func (r *syncReader) d32() int32 {
	if !r.can(4) {
		return 0
	}
	v := int32(binary.LittleEndian.Uint32(r.d[r.pos : r.pos+4]))
	r.pos += 4
	return v
}
func (r *syncReader) ud() uint32 {
	if !r.can(4) {
		return 0
	}
	v := binary.LittleEndian.Uint32(r.d[r.pos : r.pos+4])
	r.pos += 4
	return v
}
func (r *syncReader) t() float32 {
	if !r.can(4) {
		return 0
	}
	v := math.Float32frombits(binary.LittleEndian.Uint32(r.d[r.pos : r.pos+4]))
	r.pos += 4
	return v
}
func (r *syncReader) slice(n int) []byte {
	if n <= 0 || !r.can(n) {
		return nil
	}
	out := r.d[r.pos : r.pos+n]
	r.pos += n
	return out
}
func (r *syncReader) b(n int) []byte {
	if n <= 0 || !r.can(n) {
		return []byte{}
	}
	out := make([]byte, n)
	copy(out, r.d[r.pos:r.pos+n])
	r.pos += n
	return out
}
func (r *syncReader) advance(n int) {
	if n < 0 || !r.can(n) {
		return
	}
	r.pos += n
}
func (r *syncReader) uhv() Half3 {
	if !r.can(6) {
		return Half3{}
	}
	return Half3{X: r.uh(), Y: r.uh(), Z: r.uh()}
}
func (r *syncReader) tv() Half3 {
	if !r.can(12) {
		return Half3{}
	}
	return half3Of(r.t(), r.t(), r.t())
}

func writeHV(w *matchudp.Writer, h Half3) { w.WriteH(h.X).WriteH(h.Y).WriteH(h.Z) }
func writeTV(w *matchudp.Writer, h Half3) {
	p := vecOf(h)
	w.WriteT(p[0]).WriteT(p[1]).WriteT(p[2])
}

func newPlayer(slot int) *PlayerModel {
	return &PlayerModel{
		Slot:           slot,
		Team:           slot % 2,
		Life:           100,
		MaxLife:        100,
		PlayerIDByUser: -2,
		PlayerIDBySrv:  -1,
		RespawnByUser:  -2,
		RespawnBySrv:   -1,
		Ping:           5,
		Dead:           true,
		NeverRespawn:   true,
		Integrity:      true,
	}
}

func (p *PlayerModel) comparePeer(peer string) bool {
	return p.Client != "" && peer != "" && p.Client == peer
}
func (p *PlayerModel) respawnIsValid() bool   { return p.RespawnBySrv == p.RespawnByUser }
func (p *PlayerModel) accountIdIsValid() bool { return p.PlayerIDBySrv == p.PlayerIDByUser }
func (p *PlayerModel) checkLifeValue() {
	if p.Life > p.MaxLife {
		p.Life = p.MaxLife
	}
}
func (p *PlayerModel) resetLife() { p.Life = p.MaxLife }

func (p *PlayerModel) resetAllInfos(cfg MatchConfig) {
	p.Client = ""
	p.StartTime = 0
	p.PlayerIDByUser = -2
	p.PlayerIDBySrv = -1
	p.Integrity = true
	p.resetBattleInfos(cfg)
}

func (p *PlayerModel) resetBattleInfos(cfg MatchConfig) {
	p.RespawnByUser = -2
	p.RespawnBySrv = -1
	p.Immortal = false
	p.Dead = true
	p.NeverRespawn = true
	p.WeaponID = 0
	p.Accessory = 0
	p.Extensions = 0
	p.WeaponClass = 0
	p.LastPing = 0
	p.LastDie = 0
	p.C4First = 0
	p.C4Time = 0
	p.Position = Half3{}
	p.LastPos = Half3{}
	p.LastPosAt = 0
	p.RespawnGraceUntil = 0
	p.Life = 100
	p.MaxLife = 100
	p.Ping = 5
	p.Latency = 0
	p.PlantDuration = cfg.PlantDuration
	p.DefuseDuration = cfg.DefuseDuration
}

func newRoom(uid, seed uint32) *RoomModel {
	r := &RoomModel{
		UniqueRoomID: uid,
		RoomSeed:     seed,
		SourceToMap:  -1,
		Bar1:         6000,
		Bar2:         6000,
		Default1:     6000,
		Default2:     6000,
		Dropped:      make(map[int]struct{}),
		Kicked:       make(map[int]struct{}),
		LeaderSlot:   -1,
	}
	for i := 0; i < 18; i++ {
		r.Players[i] = newPlayer(i)
	}
	for i := 0; i < 200; i++ {
		r.Objects[i] = &ObjectInfo{ID: i, Life: 100}
	}
	return r
}

func (r *RoomModel) GetPlayer(slot int) *PlayerModel {
	if slot < 0 || slot >= 18 {
		return nil
	}
	return r.Players[slot]
}

func (r *RoomModel) GetActive(slot int) *PlayerModel {
	p := r.GetPlayer(slot)
	if p != nil && p.Client != "" {
		return p
	}
	return nil
}

func (r *RoomModel) GetByPeer(slot int, peer string) *PlayerModel {
	p := r.GetPlayer(slot)
	if p != nil && p.comparePeer(peer) {
		return p
	}
	return nil
}

func (r *RoomModel) GetObject(id int) *ObjectInfo {
	if id < 0 || id >= len(r.Objects) {
		return nil
	}
	return r.Objects[id]
}

func (r *RoomModel) objectsIsValid() bool { return r.ServerRound == r.ObjsSyncRound }

func (r *RoomModel) GetPlayersCount() int {
	n := 0
	for _, p := range r.Players {
		if p.Client != "" {
			n++
		}
	}
	return n
}

type objectHitInfo struct {
	typ          int
	objSyncID    int
	objID        int
	objLife      int
	killerSlot   int
	animID1      int
	animID2      int
	destroyState int
	weaponID     int
	accessory    int
	extensions   int
	specialUse   float64
	position     Half3
	hitPart      int
	deathType    int
}

type deathServerData struct {
	player     *PlayerModel
	deathType  int
	assistSlot int
}

type assistServerData struct {
	roomID     int
	killer     int
	victim     int
	isKiller   bool
	victimDead bool
	isAssist   bool
}

type packetModel struct {
	data        []byte
	peer        string
	receiveDate int64
	opcode      uint8
	slot        uint8
	time        float32
	round       uint8
	length      uint16
	respawn     uint8
	roundNumber uint8
	accountID   uint8
	unk1        uint8
	unk2        uint32
	withEnd     []byte
	withoutEnd  []byte
}

type actionModel struct {
	length  uint16
	slot    uint16
	subHead uint8
	flag    uint32
	data    []byte
}

type warnEntry struct {
	at int64
	n  int
}

type Core struct {
	Cfg            MatchConfig
	Rooms          []*RoomModel
	roomMap        map[uint64]*RoomModel
	decRotBuf      []byte
	decWithEndBuf  []byte
	assists        []*assistServerData
	data           *MatchData
	now            func() int64
	random         func() float64
	out            Sink
	allowRoom      func(uid, seed uint32) bool
	cipherBytes    func() []byte
	fastRng        *mrand.Rand
	pendingRespawn map[string]RespawnSyncIn
	hostPeer       func(room *RoomModel, peer string) bool
	fireLog        map[string][]int64
	rateStrikes    map[string][]int64
	speedStrikes   map[string][]int64
	strikes        map[string][]int64
	warned         map[string]*warnEntry
	maps           map[int]*MapModel
	Stats          Stats
}

func roomMapKey(uid, seed uint32) uint64 {
	return (uint64(uid) << 32) | uint64(seed)
}

func New(out Sink, opts Options) *Core {
	cfg := DefaultConfig()
	if opts.Config != nil {
		cfg = *opts.Config
		if cfg.UDPVersion == "" {
			cfg.UDPVersion = DefaultConfig().UDPVersion
		}
	}
	data := opts.Data
	if data == nil {
		data = &MatchData{CharaHP: map[int]int{}, Maps: map[int]MapData{}}
	}
	now := opts.Now
	if now == nil {
		now = func() int64 { return time.Now().UnixMilli() }
	}
	rnd := opts.Random
	if rnd == nil {
		rnd = mrand.Float64
	}
	allow := opts.AllowRoom
	if allow == nil {
		allow = func(uint32, uint32) bool { return true }
	}
	var seedBytes [8]byte
	_, _ = rand.Read(seedBytes[:])
	fastRng := mrand.New(mrand.NewSource(int64(binary.LittleEndian.Uint64(seedBytes[:]))))
	return &Core{
		Cfg:            cfg,
		roomMap:        make(map[uint64]*RoomModel, 16),
		decRotBuf:      make([]byte, 8192),
		decWithEndBuf:  make([]byte, 8192),
		data:           data,
		now:            now,
		random:         rnd,
		out:            out,
		allowRoom:      allow,
		cipherBytes:    opts.CipherBytes,
		fastRng:        fastRng,
		pendingRespawn: make(map[string]RespawnSyncIn),
		hostPeer:       opts.HostPeer,
		fireLog:        make(map[string][]int64),
		rateStrikes:    make(map[string][]int64),
		speedStrikes:   make(map[string][]int64),
		strikes:        make(map[string][]int64),
		warned:         make(map[string]*warnEntry),
		maps:           make(map[int]*MapModel),
	}
}

func (c *Core) log(line string) {
	if c.out != nil {
		c.out.Log(line)
	}
}

func (c *Core) duration(ms int64) float64 {
	return float64(c.now()-ms) / 1000.0
}

func (c *Core) send(peer string, data []byte, reliable bool) {
	if peer == "" || len(data) == 0 || c.out == nil {
		return
	}
	c.Stats.Tx++
	c.out.Send(peer, data, reliable)
}

func (c *Core) ref(r *RoomModel) RoomRef {
	return RoomRef{
		RoomID:       r.RoomID,
		ChannelID:    r.ChannelID,
		ServerID:     r.ServerID,
		UniqueRoomID: r.UniqueRoomID,
		RoomSeed:     r.RoomSeed,
	}
}

func (c *Core) GetRoom(uid, seed uint32) *RoomModel {
	if c.roomMap != nil {
		if r, ok := c.roomMap[roomMapKey(uid, seed)]; ok {
			return r
		}
	}
	for _, r := range c.Rooms {
		if r.UniqueRoomID == uid && r.RoomSeed == seed {
			if c.roomMap != nil {
				c.roomMap[roomMapKey(uid, seed)] = r
			}
			return r
		}
	}
	return nil
}

func (c *Core) createOrGetRoom(uid, seed uint32) *RoomModel {
	if r := c.GetRoom(uid, seed); r != nil {
		return r
	}
	if !c.allowRoom(uid, seed) {
		c.log(fmt.Sprintf("register for a room this host does not serve (uid 0x%x seed 0x%x)", uid, seed))
		return nil
	}
	room := newRoom(uid, seed)
	room.ServerID = roomInfo(uid, 2)
	room.ChannelID = roomInfo(uid, 1)
	room.RoomID = roomInfo(uid, 0)
	room.MapID = roomInfo(seed, 2)
	room.RoomType = roomInfo(seed, 0)
	room.Rule = roomInfo(seed, 1)
	c.Rooms = append(c.Rooms, room)
	if c.roomMap == nil {
		c.roomMap = make(map[uint64]*RoomModel, 16)
	}
	c.roomMap[roomMapKey(uid, seed)] = room
	return room
}

func (c *Core) removeRoom(room *RoomModel) {
	if c.roomMap != nil {
		delete(c.roomMap, roomMapKey(room.UniqueRoomID, room.RoomSeed))
	}
	for i, r := range c.Rooms {
		if r == room {
			c.Rooms = append(c.Rooms[:i], c.Rooms[i+1:]...)
			break
		}
	}
}

// EndRoom tears down a room when Server.Game sends ENDBATTLE and returns connected peers to close.
func (c *Core) EndRoom(uid, seed uint32) []string {
	room := c.GetRoom(uid, seed)
	if room == nil {
		return nil
	}
	var peers []string
	for _, p := range room.Players {
		if p.Client != "" {
			peers = append(peers, p.Client)
		}
	}
	prefix := fmt.Sprintf("%d:%d:", uid, seed)
	for k := range c.pendingRespawn {
		if len(k) >= len(prefix) && k[:len(prefix)] == prefix {
			delete(c.pendingRespawn, k)
		}
	}
	uidPrefix := fmt.Sprintf("%d:", uid)
	for k := range c.fireLog {
		if len(k) >= len(uidPrefix) && k[:len(uidPrefix)] == uidPrefix {
			delete(c.fireLog, k)
		}
	}
	for k := range c.rateStrikes {
		if len(k) >= len(uidPrefix) && k[:len(uidPrefix)] == uidPrefix {
			delete(c.rateStrikes, k)
		}
	}
	for k := range c.speedStrikes {
		if len(k) >= len(uidPrefix) && k[:len(uidPrefix)] == uidPrefix {
			delete(c.speedStrikes, k)
		}
	}
	for k := range c.strikes {
		if len(k) >= len(uidPrefix) && k[:len(uidPrefix)] == uidPrefix {
			delete(c.strikes, k)
		}
	}
	if len(c.assists) > 0 {
		keptAssists := c.assists[:0]
		for _, a := range c.assists {
			if a != nil && a.roomID != room.RoomID {
				keptAssists = append(keptAssists, a)
			}
		}
		c.assists = keptAssists
	}
	if len(c.warned) > 256 {
		clear(c.warned)
	}
	c.removeRoom(room)
	return peers
}

// SetLeaderSlot updates the room's leader slot for AI bot record authorization.
func (c *Core) SetLeaderSlot(uid, seed uint32, leaderSlot int) {
	if r := c.GetRoom(uid, seed); r != nil {
		r.LeaderSlot = leaderSlot
	}
}

func (c *Core) Receive(peer string, buf []byte) {
	if len(buf) < 22 || len(buf) > 8096 {
		return
	}
	c.Stats.Rx++
	r := &syncReader{d: buf}
	p := &packetModel{
		data: buf, peer: peer, receiveDate: c.now(),
		opcode: r.c(), slot: r.c(), time: r.t(), round: r.c(), length: r.uh(), respawn: r.c(),
		roundNumber: r.c(), accountID: r.c(), unk1: r.c(), unk2: r.ud(),
	}
	if p.length == 0 || int(p.length) > len(buf) {
		return
	}
	c.getDecryptedData(p)
	if p.withEnd == nil || p.withoutEnd == nil || len(p.withEnd) < 4 {
		return
	}
	sr := &syncReader{d: p.withEnd}
	switch p.opcode {
	case matchudp.OpPVP:
		c.processPvp(peer, sr, p, len(p.withoutEnd))
	case matchudp.OpRegister:
		c.processRegister(peer, sr, p)
	case matchudp.OpUnregister:
		c.processUnregister(peer, sr, p)
	case matchudp.OpPing:
		c.processPing(peer, sr, p)
	case 4, 131, 132:
		c.Stats.Dropped++
		c.log(fmt.Sprintf("opcode %d (AI / bot mode) is not ported", p.opcode))
	default:
		c.log(fmt.Sprintf("MATCH Opcode Not Found: [%d]", p.opcode))
	}
}

func isUdp121Handshake(p *packetModel) bool {
	return (p.opcode == 65 || p.opcode == 67) && p.length == 38 && len(p.data) >= 38 &&
		binary.LittleEndian.Uint32(p.data[17:21]) == 0x34282e8c &&
		binary.LittleEndian.Uint32(p.data[21:25]) == 0x2b3c3014 &&
		binary.LittleEndian.Uint32(p.data[25:29]) == 0x000705e4
}

func (c *Core) ensureScratchBuf(buf []byte, need int) []byte {
	if cap(buf) >= need {
		return buf[:need]
	}
	return make([]byte, need)
}

func (c *Core) tryDecryptUdp121(p *packetModel) bool {
	if len(p.data) < int(p.length) || p.length < 38 {
		return false
	}
	regionLen := int(p.length) - 25
	if regionLen < 13 {
		return false
	}
	c.decRotBuf = c.ensureScratchBuf(c.decRotBuf, regionLen)
	unrot := c.decRotBuf[:regionLen]
	copy(unrot, p.data[25:25+regionLen])
	matchudp.BitwiseDecryptInPlace(unrot, (int(p.length)%6)+1)
	blobLen := regionLen - 9
	if !(blobLen >= 4 && unrot[0] < 32 && unrot[1] < 32 && unrot[3] >= 2 && unrot[3] <= 9) {
		return false
	}
	c.decWithEndBuf = c.ensureScratchBuf(c.decWithEndBuf, blobLen+9)
	plain, ok := matchudp.Udp121DecryptC2STo(c.decWithEndBuf[:0], unrot, blobLen, p.data[2:6], p.data[13:17])
	if !ok {
		return false
	}
	need := len(plain) + 9
	if cap(c.decWithEndBuf) < need {
		grown := make([]byte, need)
		copy(grown, plain)
		c.decWithEndBuf = grown
	} else {
		c.decWithEndBuf = c.decWithEndBuf[:need]
	}
	withEnd := c.decWithEndBuf[:need]
	copy(withEnd[len(plain):], unrot[blobLen:blobLen+9])
	p.withEnd = withEnd
	p.withoutEnd = withEnd[:len(plain)]
	return true
}

func (c *Core) getDecryptedData(p *packetModel) {
	if isUdp121Handshake(p) {
		w := matchudp.NewWriter(13)
		w.WriteI16(-31247).WriteI16(1733).WriteB(p.data[29:37]).WriteC(p.data[37])
		p.withEnd = w.Bytes()
		p.withoutEnd = []byte{}
		return
	}
	if (p.opcode == 3 || p.opcode == 4 || p.opcode == 131 || p.opcode == 132) && c.tryDecryptUdp121(p) {
		return
	}
	if len(p.data) >= int(p.length) {
		n := int(p.length) - 17
		if n < 9 {
			return
		}
		c.decRotBuf = c.ensureScratchBuf(c.decRotBuf, n)
		src := c.decRotBuf[:n]
		copy(src, p.data[17:int(p.length)])
		matchudp.BitwiseDecryptInPlace(src, (int(p.length)%6)+1)
		p.withEnd = src
		p.withoutEnd = src[:len(src)-9]
	}
}

func (c *Core) processRegister(peer string, sr *syncReader, p *packetModel) {
	version := fmt.Sprintf("%d.%d", sr.h(), sr.h())
	sr.advance(len(p.withoutEnd) - 4)
	uid := sr.ud()
	seed := sr.ud()
	sr.c()
	room := c.createOrGetRoom(uid, seed)
	if room == nil {
		return
	}
	player := c.addPlayer(room, peer, p, version)
	if player == nil {
		// Idempotent re-register from the same already-connected peer (client retries every 700ms until CONNECT arrives).
		existing := room.GetPlayer(int(p.slot))
		if existing != nil && existing.comparePeer(peer) && c.Cfg.UDPVersion == version {
			c.send(existing.Client, protocolConnect, true)
		}
		return
	}
	if !player.Integrity && !player.RestoreKeep {
		player.resetBattleInfos(c.Cfg)
	}
	player.RestoreKeep = false
	c.send(player.Client, protocolConnect, true)
	c.log(fmt.Sprintf("Player Connected. [%s] slot %d", peer, p.slot))
	pkey := fmt.Sprintf("%d:%d:%d", room.UniqueRoomID, room.RoomSeed, p.slot)
	if pend, ok := c.pendingRespawn[pkey]; ok {
		delete(c.pendingRespawn, pkey)
		c.RespawnSync(pend)
	}
}

func (c *Core) processUnregister(peer string, sr *syncReader, p *packetModel) {
	version := fmt.Sprintf("%d.%d", sr.h(), sr.h())
	sr.advance(len(p.withoutEnd) - 4)
	uid := sr.ud()
	seed := sr.ud()
	sr.c()
	room := c.GetRoom(uid, seed)
	if room == nil {
		return
	}
	if c.removePlayer(room, peer, int(p.slot), version) {
		c.log(fmt.Sprintf("Player Disconnected. [%s] slot %d", peer, p.slot))
	}
	if room.GetPlayersCount() == 0 {
		c.removeRoom(room)
	}
}

func (c *Core) addPlayer(room *RoomModel, peer string, p *packetModel, udp string) *PlayerModel {
	if c.Cfg.UDPVersion != udp {
		c.log(fmt.Sprintf("Wrong UDP Version (%s); Player can't be connected into it!", udp))
		return nil
	}
	player := room.GetPlayer(int(p.slot))
	if player == nil {
		return nil
	}
	if _, kicked := room.Kicked[int(p.slot)]; kicked {
		c.log(fmt.Sprintf("slot %d was dropped by the anti-cheat: register refused", p.slot))
		return nil
	}
	if !player.comparePeer(peer) {
		player.Client = peer
		player.StartTime = p.receiveDate
		player.PlayerIDByUser = int(p.accountID)
		return player
	}
	return nil
}

func (c *Core) removePlayer(room *RoomModel, peer string, slot int, udp string) bool {
	if c.Cfg.UDPVersion != udp {
		return false
	}
	player := room.GetPlayer(slot)
	if player != nil && player.comparePeer(peer) {
		player.resetAllInfos(c.Cfg)
		return true
	}
	return false
}

func (c *Core) PeerClosed(peer string) {
	rooms := append([]*RoomModel(nil), c.Rooms...)
	for _, room := range rooms {
		for _, pl := range room.Players {
			if pl.Client == peer {
				pl.resetAllInfos(c.Cfg)
			}
		}
		if room.GetPlayersCount() == 0 {
			c.removeRoom(room)
		}
	}
}

func (c *Core) processPing(peer string, sr *syncReader, p *packetModel) {
	uid := sr.ud()
	sr.c()
	seed := sr.ud()
	room := c.GetRoom(uid, seed)
	if room == nil {
		return
	}
	player := room.GetByPeer(int(p.slot), peer)
	if player == nil {
		return
	}
	player.LastPing = p.receiveDate
	c.send(peer, p.data, false)
	if c.Cfg.SendPingSync && c.out != nil {
		player.Latency = 0
		player.Ping = 5
		c.out.Game(GameSyncOut{
			Type: "ping", Room: c.ref(room), Slot: player.Slot, Ping: player.Ping, Latency: player.Latency,
		})
	}
}

func (c *Core) processPvp(peer string, sr *syncReader, p *packetModel, basicLen int) {
	sr.advance(basicLen)
	uid := sr.ud()
	ded := sr.c()
	seed := sr.ud()
	room := c.GetRoom(uid, seed)
	if room == nil {
		return
	}
	player1 := room.GetByPeer(int(p.slot), peer)
	if player1 == nil || player1.PlayerIDBySrv != int(p.accountID) {
		c.Stats.Dropped++
		return
	}
	player1.RespawnByUser = int(p.respawn)
	if room.StartTime == 0 {
		c.Stats.Dropped++
		return
	}
	actions, reliable, actionsW := c.writePlayerActionDataPooled(p.withoutEnd, room, p.time, p)
	defer matchudp.ReleaseWriter(actionsW)
	senderSlot := uint8(255)
	if room.BotMode {
		senderSlot = p.slot
	}
	code := c.BaseWriteCode(4, actions, senderSlot, float32(c.duration(room.StartTime)), p.round, p.respawn, p.roundNumber, p.accountID)
	flag1 := !room.BotMode && ded != 255
	for _, player2 := range room.Players {
		flag2 := player2.Slot != int(p.slot)
		if player2.Client != "" && player1.accountIdIsValid() && ((ded == 255 && flag2) || (room.BotMode && flag2) || flag1) {
			c.Stats.Relayed++
			c.send(player2.Client, code, reliable)
		}
	}
}

func (c *Core) writePlayerActionData(data []byte, room *RoomModel, pktTime float32, packet *packetModel) ([]byte, bool) {
	b, rel, w := c.writePlayerActionDataPooled(data, room, pktTime, packet)
	out := make([]byte, len(b))
	copy(out, b)
	matchudp.ReleaseWriter(w)
	return out, rel
}

func (c *Core) writePlayerActionDataPooled(data []byte, room *RoomModel, pktTime float32, packet *packetModel) ([]byte, bool, *matchudp.Writer) {
	C := syncReader{d: data}
	var objs []objectHitInfo
	S := matchudp.AcquireWriter(len(data) + 64)
	reliable := false
	for index := 0; index < 18; index++ {
		stop := false
		length, ok := C.uhEx()
		if !ok {
			break
		}
		slot := C.uh()
		subHead := C.c()
		if subHead == 255 {
			break
		}
		S.WriteH(length).WriteH(slot).WriteC(subHead)
		switch subHead {
		case matchudp.SubUser, matchudp.SubStageInfoChara:
			a := actionModel{length: length, slot: slot, subHead: subHead, flag: C.ud(), data: C.slice(int(length) - 9)}
			if int(slot) != int(packet.slot) && c.hostPeer != nil && !c.hostPeer(room, packet.peer) {
				S.Truncate(S.Len() - 5)
				c.reject(room, packet, "record", fmt.Sprintf("a record for slot %d", slot), true)
				if len(a.data) == 0 && int(a.length)-9 != 0 {
					stop = true
				}
				break
			}
			if hasFlag(a.flag, matchudp.EvWeaponSync) && packet.opcode != 4 && (a.flag&(matchudp.EvDropWeapon|matchudp.EvGetWeaponForClient)) != 0 {
				a.flag = a.flag &^ matchudp.EvWeaponSync
			}
			mObjs, mW := c.method0Pooled(&a, room, pktTime, packet)
			mOut := mW.RawBytes()
			objs = append(objs, mObjs...)
			if (a.flag & reliableEventsMask) != 0 {
				reliable = true
			}
			S.Truncate(S.Len() - 5)
			S.WriteH(uint16(len(mOut) + 9)).WriteH(a.slot).WriteC(a.subHead).WriteD(a.flag).WriteB(mOut)
			matchudp.ReleaseWriter(mW)
			if len(a.data) == 0 && int(a.length)-9 != 0 {
				stop = true
			}
		case matchudp.SubGrenade:
			S.WriteB(C.slice(4)).WriteH(C.uh()).WriteI32(C.d32()).WriteC(C.c()).WriteC(C.c()).
				WriteH(C.uh()).WriteH(C.uh()).WriteH(C.uh()).
				WriteI32(C.d32()).WriteI32(C.d32()).WriteI32(C.d32())
			reliable = true
		case matchudp.SubDroppedWeapon:
			writeHV(S, C.uhv())
			S.WriteH(C.uh()).WriteH(C.uh()).WriteH(C.uh()).WriteH(C.uh()).WriteC(C.c()).WriteB(C.slice(16))
			reliable = true
		case matchudp.SubObjectStatic:
			S.WriteH(C.uh()).WriteH(C.uh()).WriteC(C.c())
			reliable = true
		case matchudp.SubObjectMove:
			S.WriteB(C.slice(16))
		case matchudp.SubObjectAnim:
			S.WriteH(C.uh()).WriteC(C.c()).WriteC(C.c()).WriteT(C.t())
			reliable = true
		case matchudp.SubStageInfoObjectStatic:
			S.WriteC(C.c())
			reliable = true
		case matchudp.SubStageInfoObjectAnim:
			S.WriteC(C.c()).WriteH(C.uh()).WriteT(C.t()).WriteC(C.c()).WriteC(C.c())
			reliable = true
		case matchudp.SubStageInfoObjectControl:
			S.WriteB(C.slice(9))
			reliable = true
		default:
			c.log(fmt.Sprintf("PVP Sub Head: '%d'", subHead))
		}
		if stop {
			break
		}
	}
	if len(objs) > 0 {
		writeEventsActionCode(S, objs)
		reliable = true
	}
	return S.RawBytes(), reliable, S
}

func (c *Core) method0Pooled(A *actionModel, room *RoomModel, pktTime float32, packet *packetModel) ([]objectHitInfo, *matchudp.Writer) {
	var objs []objectHitInfo
	S := matchudp.AcquireWriter(len(A.data) + 16)
	if len(A.data) == 0 {
		return objs, S
	}
	C := &syncReader{d: A.data}
	var num1 uint32
	player := room.GetPlayer(int(A.slot))
	cfg := c.Cfg

	if hasFlag(A.flag, matchudp.EvActionState) {
		num1 += matchudp.EvActionState
		action, value, flag := C.uh(), C.c(), C.c()
		if !room.BotMode && player != nil && player.Equip != nil {
			equip := player.Equip
			num2, num3, num4 := 0, 0, 0
			if hasFlag(uint32(flag), wsPrimary) {
				num2 = equip.WpnPrimary
				if IDStatics(equip.Accessory, 1) == 30 {
					num3 = IDStatics(equip.Accessory, 3) & 0xff
				}
			}
			if hasFlag(uint32(flag), wsSecondary) {
				num2 = equip.WpnSecondary
			}
			if hasFlag(uint32(flag), wsMelee) {
				num2 = equip.WpnMelee
			}
			if hasFlag(uint32(flag), wsExplosive) {
				num2 = equip.WpnExplosive
			}
			if hasFlag(uint32(flag), wsSpecial) {
				num2 = equip.WpnSpecial
			}
			if hasFlag(uint32(flag), wsMission) && room.RoomType == roomCondBomb {
				num2 = 5009001
			}
			if hasFlag(uint32(flag), wsDual) {
				num4 = 16
				if hasFlag(uint32(action), actionUnk2048) || hasFlag(uint32(action), actionUnk4096) {
					num2 = equip.WpnPrimary
				}
			}
			if hasFlag(uint32(flag), wsExt) {
				num4 = 16
				if hasFlag(uint32(action), actionUnk2048) || hasFlag(uint32(action), actionUnk4096) {
					num2 = equip.WpnSecondary
				}
			}
			objs = append(objs, objectHitInfo{typ: 6, objID: player.Slot, weaponID: num2, accessory: num3, extensions: num4})
		}
		S.WriteH(action).WriteC(value).WriteC(flag)
	}
	if hasFlag(A.flag, matchudp.EvAnimation) {
		num1 += matchudp.EvAnimation
		S.WriteH(C.uh()).WriteH(C.uh()).WriteH(C.uh()).WriteH(C.uh())
	}
	if hasFlag(A.flag, matchudp.EvPosRotation) {
		num1 += matchudp.EvPosRotation
		camX, camY, area, rz, rx, ry := C.uh(), C.uh(), C.uh(), C.uh(), C.uh(), C.uh()
		if player != nil {
			newPos := Half3{X: rx, Y: ry, Z: rz}
			if int(A.slot) == int(packet.slot) {
				c.checkMoveSpeed(room, player, packet, newPos)
			}
			player.Position = newPos
		}
		A.flag |= matchudp.EvSoundPosRotation
		S.WriteH(camX).WriteH(camY).WriteH(area).WriteH(rz).WriteH(rx).WriteH(ry)
	}
	if hasFlag(A.flag, matchudp.EvSoundPosRotation) {
		num1 += matchudp.EvSoundPosRotation
		S.WriteT(pktTime)
	}
	if hasFlag(A.flag, matchudp.EvUseObject) {
		num1 += matchudp.EvUseObject
		n := int(C.c())
		type useObjInfo struct {
			objectID   uint16
			use        uint8
			spaceFlags uint8
		}
		infos := make([]useObjInfo, 0, n)
		for i := 0; i < n; i++ {
			infos = append(infos, useObjInfo{objectID: C.uh(), use: C.c(), spaceFlags: C.c()})
		}
		kept := infos[:0]
		for _, u := range infos {
			if !room.BotMode && u.objectID != 0xffff {
				oi := room.GetObject(int(u.objectID))
				if oi != nil {
					skipObj := false
					if hasFlag(uint32(u.spaceFlags), heliInMove) && oi.UseDate == 0 {
						skipObj = true
					}
					if hasFlag(uint32(u.spaceFlags), heliStopped) {
						if oi.Animation != nil && oi.Animation.ID == 0 && oi.Model != nil {
							oi.Model.getAnim(c, oi.Animation.NextAnim, 0, 0, oi)
						}
					}
					if !skipObj {
						anim2 := 255
						if oi.Animation != nil {
							anim2 = oi.Animation.ID
						}
						objs = append(objs, objectHitInfo{
							typ: 3, objSyncID: 1, objID: oi.ID, objLife: oi.Life,
							animID1: 255, animID2: anim2, specialUse: c.duration(oi.UseDate),
						})
					}
				}
				kept = append(kept, u)
			}
		}
		S.WriteC(uint8(len(kept)))
		for _, u := range kept {
			S.WriteH(u.objectID).WriteC(u.use).WriteC(u.spaceFlags)
		}
	}
	if hasFlag(A.flag, matchudp.EvActionForObjectSync) {
		num1 += matchudp.EvActionForObjectSync
		u1, u2 := C.c(), C.c()
		if player != nil {
			c.syncInfo(room, &objs, 1)
		}
		S.WriteC(u1).WriteC(u2)
	}
	if hasFlag(A.flag, matchudp.EvRadioChat) {
		num1 += matchudp.EvRadioChat
		S.WriteC(C.c()).WriteC(C.c())
	}
	if hasFlag(A.flag, matchudp.EvWeaponSync) {
		wid := int(C.d32())
		acc, ext := C.c(), C.c()
		st, hasSt := c.statsOf(wid)
		if player != nil && (!hasSt || !st.Mission) && c.hasLoadoutWeapon(player, wid) == nil {
			A.flag &^= matchudp.EvWeaponSync
		} else {
			num1 += matchudp.EvWeaponSync
			if player != nil {
				player.WeaponID = wid
				player.Accessory = int(acc)
				player.Extensions = int(ext)
				player.WeaponClass = IDStatics(wid, 2)
				c.syncInfo(room, &objs, 2)
			}
			S.WriteI32(int32(wid)).WriteC(acc).WriteC(ext)
		}
	}
	if hasFlag(A.flag, matchudp.EvWeaponRecoil) {
		num1 += matchudp.EvWeaponRecoil
		S.WriteT(C.t()).WriteT(C.t()).WriteT(C.t()).WriteT(C.t()).WriteT(C.t()).
			WriteC(C.c()).WriteI32(C.d32()).WriteC(C.c()).WriteC(C.c())
	}
	if hasFlag(A.flag, matchudp.EvHpSync) {
		num1 += matchudp.EvHpSync
		S.WriteH(C.uh())
	}
	if hasFlag(A.flag, matchudp.EvSuicide) {
		num1 += matchudp.EvSuicide
		n := int(C.c())
		type suicideHit struct {
			pos       Half3
			weaponID  int32
			accessory uint8
			ext       uint8
			hitInfo   uint32
		}
		hits := make([]suicideHit, 0, n)
		for i := 0; i < n; i++ {
			hits = append(hits, suicideHit{pos: C.uhv(), weaponID: C.d32(), accessory: C.c(), ext: C.c(), hitInfo: C.ud()})
		}
		var deaths []deathServerData
		if player != nil {
			objectID := -1
			weaponID := 0
			kept := hits[:0]
			for _, s := range hits {
				if !player.Dead && player.Life > 0 {
					dmg := int(s.hitInfo >> 20)
					killerID := int((s.hitInfo >> 11) & 511)
					ot := int((s.hitInfo >> 10) & 1)
					part := int((s.hitInfo >> 4) & 63)
					death := int(s.hitInfo & 15)
					if ot == 1 || ot == 0 {
						objectID = killerID
					}
					weaponID = int(s.weaponID)
					c.simpleDeath(room, &deaths, &objs, player, player, dmg, weaponID, part, death)
					if dmg > 0 {
						if cfg.UseHitMarker {
							c.hitMarker(room, player, death, hitTypeNormal, dmg)
						}
						objs = append(objs, objectHitInfo{
							typ: 2, objID: player.Slot, objLife: player.Life, hitPart: part,
							killerSlot: objectID, position: s.pos, deathType: death, weaponID: weaponID,
						})
					}
					kept = append(kept, s)
				}
			}
			hits = kept
			if len(deaths) > 0 {
				c.deathSync(room, player, objectID, weaponID, deaths)
			}
		} else {
			hits = nil
		}
		S.WriteC(uint8(len(hits)))
		for _, s := range hits {
			writeHV(S, s.pos)
			S.WriteI32(s.weaponID).WriteC(s.accessory).WriteC(s.ext).WriteD(s.hitInfo)
		}
	}
	if hasFlag(A.flag, matchudp.EvMissionData) {
		num1 += matchudp.EvMissionData
		plantTime := C.t()
		bomb := C.c()
		bombEnum := int(bomb & 15)
		bombID := int(bomb >> 4)
		if room.Map != nil && player != nil && !player.Dead && plantTime > 0 && (bombEnum&bombFlagStop) == 0 && bombID >= 0 && bombID < len(room.Map.Bombs) {
			bp := room.Map.Bombs[bombID]
			isDefuse := (bombEnum & bombFlagDefuse) != 0
			var target Half3
			if isDefuse {
				target = room.BombPosition
			} else if (bombEnum & bombFlagStart) != 0 {
				target = bp.Position
			}
			d5 := dist3(vecOf(player.Position), vecOf(target))
			team := swappedTeam(player, room)
			if (bp.EveryWhere || d5 <= 2) && ((team == teamCT && isDefuse) || (team == teamFR && !isDefuse)) {
				if player.C4Time != plantTime {
					player.C4First = c.now()
					player.C4Time = plantTime
				}
				dur := c.duration(player.C4First)
				need := player.PlantDuration
				if isDefuse {
					need = player.DefuseDuration
				}
				if (float64(pktTime) >= float64(plantTime)+need || dur >= need) && ((!room.HasC4 && (bombEnum&bombFlagStart) != 0) || (room.HasC4 && isDefuse)) {
					room.HasC4 = !room.HasC4
					bomb |= 2
					t := 0
					if isDefuse {
						t = 1
					}
					c.bombSync(room, player, t, bombID)
				}
			}
		}
		S.WriteT(plantTime).WriteC(bomb)
	}
	if hasFlag(A.flag, matchudp.EvDropWeapon) {
		num1 += matchudp.EvDropWeapon
		d := readDropInfo(C)
		room.Dropped[c.groupOf(int(d.weaponID))] = struct{}{}
		var counter uint8
		if !room.BotMode {
			room.DropCounter = (room.DropCounter + 1) & 0xff
			if room.DropCounter > cfg.MaxDropWpnCount {
				room.DropCounter = 0
			}
			counter = uint8(room.DropCounter)
			if player != nil && player.Equip != nil {
				s := IDStatics(int(d.weaponID), 1)
				if s == 1 {
					player.Equip.WpnPrimary = 0
				} else if s == 2 {
					player.Equip.WpnSecondary = 0
				}
			}
		}
		writeDropInfo(S, d, cfg, d.flags+counter)
	}
	if hasFlag(A.flag, matchudp.EvGetWeaponForClient) {
		num1 += matchudp.EvGetWeaponForClient
		d := readDropInfo(C)
		if player != nil && player.Loadout != nil {
			if _, ok := room.Dropped[c.groupOf(int(d.weaponID))]; ok {
				c.addToLoadout(player.Loadout, int(d.weaponID))
			}
		}
		if !room.BotMode && player != nil && player.Equip != nil {
			s := IDStatics(int(d.weaponID), 1)
			if s == 1 {
				player.Equip.WpnPrimary = int(d.weaponID)
			} else if s == 2 {
				player.Equip.WpnSecondary = int(d.weaponID)
			}
		}
		writeDropInfo(S, d, cfg, d.flags)
	}
	if hasFlag(A.flag, matchudp.EvFireData) {
		num1 += matchudp.EvFireData
		S.WriteC(C.c()).WriteC(C.c()).WriteI16(C.h()).WriteI32(C.d32()).WriteC(C.c()).WriteC(C.c()).WriteH(C.uh()).WriteH(C.uh()).WriteH(C.uh())
	}
	if hasFlag(A.flag, matchudp.EvCharaFireNHitData) {
		num1 += matchudp.EvCharaFireNHitData
		n := int(C.c())
		S.WriteC(uint8(n))
		for i := 0; i < n; i++ {
			S.WriteI32(C.d32()).WriteC(C.c()).WriteC(C.c()).WriteD(C.ud()).WriteI16(C.h()).WriteH(C.uh()).WriteH(C.uh()).WriteH(C.uh())
		}
	}
	if hasFlag(A.flag, matchudp.EvHitData) {
		num1 += matchudp.EvHitData
		n := int(C.c())
		hits := make([]hitDataInfo, 0, n)
		for i := 0; i < n; i++ {
			h := hitDataInfo{
				startBullet: C.tv(), endBullet: C.tv(), bulletPos: C.tv(),
				boomInfo: C.uh(), objectID: C.uh(), hitIndex: C.ud(),
				weaponID: C.d32(), accessory: C.c(), extensions: C.c(),
			}
			h.hitEnum = int((h.hitIndex >> 17) & 7)
			if h.boomInfo > 0 {
				for k := 0; k < 18; k++ {
					if (h.boomInfo & (1 << k)) != 0 {
						h.boomPlayers = append(h.boomPlayers, k)
					}
				}
			}
			h.weaponClass = IDStatics(int(h.weaponID), 2)
			hits = append(hits, h)
		}
		var deaths []deathServerData
		if player == nil {
			hits = nil
		} else {
			weaponID := 0
			propBreak := false
			for _, h := range hits {
				if c.noEffectObject(room, h.hitIndex, int(h.objectID)) {
					propBreak = true
					break
				}
			}
			singleHit := len(hits) == 1
			kept := hits[:0]
			for _, hit := range hits {
				if !c.screenHit(room, player, packet, hit, propBreak, singleHit) {
					continue
				}
				kept = append(kept, hit)
				if hit.hitEnum == hitTypeHelmetProtection || hit.hitEnum == hitTypeHeadshotProtection {
					continue
				}
				damage := int(hit.hitIndex >> 21)
				objectID := int(hit.objectID)
				part := int((hit.hitIndex >> 11) & 63)
				deathType := deathDEFAULT
				weaponID = int(hit.weaponID)
				ht := int(hit.hitIndex & 3)
				switch ht {
				case objTypeUser:
					victim := room.GetPlayer(objectID)
					if victim != nil && player.respawnIsValid() && !player.Dead && !victim.Dead && !victim.Immortal {
						if part == hitPartHEAD {
							deathType = deathHEADSHOT
						}
						if room.RoomType == roomCondDeathMatch && room.Rule == mapRuleHeadHunter && deathType != deathHEADSHOT {
							damage = 1
						} else if room.RoomType != roomCondBoss || deathType != deathHEADSHOT {
							if room.RoomType == roomCondDeathMatch && room.Rule == mapRuleChaos {
								damage = 200
							}
						} else if (room.LastRound == 1 && victim.Team == teamFR) || (room.LastRound == 2 && victim.Team == teamCT) {
							damage /= 10
						}
						c.simpleDeath(room, &deaths, &objs, player, victim, damage, weaponID, part, deathType)
						if damage > 0 {
							if cfg.UseHitMarker {
								c.hitMarker(room, player, deathType, hit.hitEnum, damage)
							}
							objs = append(objs, objectHitInfo{
								typ: 2, objID: victim.Slot, objLife: victim.Life, hitPart: part,
								killerSlot: player.Slot, position: halfSub(victim.Position, player.Position),
								deathType: deathType, weaponID: weaponID,
							})
						}
					} else {
						kept = kept[:len(kept)-1]
					}
				case objTypeUserObject:
					// relayed untouched
				case objTypeObject:
					oi := room.GetObject(objectID)
					var model *ObjectModel
					if oi != nil {
						model = oi.Model
					}
					if oi != nil && model != nil && model.Destroyable {
						if oi.Life > 0 {
							oi.Life -= damage
							if oi.Life <= 0 {
								oi.Life = 0
								c.boomDeath(room, player, damage, weaponID, &deaths, &objs, hit.boomPlayers, hitPartALL, deathOBJECTEXPLOSION)
							}
							oi.DestroyState = model.checkDestroyState(oi.Life)
							c.sabotageDestroy(room, player, model, oi, damage)
							dur := c.duration(oi.UseDate)
							if oi.Animation != nil && oi.Animation.Duration > 0 && dur >= oi.Animation.Duration {
								oi.Model.getAnim(c, oi.Animation.NextAnim, dur, oi.Animation.Duration, oi)
							}
							anim2 := 255
							if oi.Animation != nil {
								anim2 = oi.Animation.ID
							}
							syncID := 0
							if model.NeedSync {
								syncID = 1
							}
							objs = append(objs, objectHitInfo{
								typ: model.UpdateID, objID: oi.ID, objLife: oi.Life, killerSlot: int(A.slot),
								objSyncID: syncID, specialUse: dur, animID1: model.Animation, animID2: anim2, destroyState: oi.DestroyState,
							})
						}
					} else if cfg.SendFailMsg && model == nil && objectID < 0x8000 {
						c.log(fmt.Sprintf("Fire Obj: %d Map: %d Invalid Object.", objectID, room.MapID))
					}
				default:
					c.log(fmt.Sprintf("HitType: (%d) Slot: %d", ht, A.slot))
				}
			}
			hits = kept
			if len(deaths) > 0 {
				c.deathSync(room, player, 255, weaponID, deaths)
			}
		}
		S.WriteC(uint8(len(hits)))
		for _, h := range hits {
			writeTV(S, h.startBullet)
			writeTV(S, h.endBullet)
			writeTV(S, h.bulletPos)
			S.WriteH(h.boomInfo).WriteH(h.objectID).WriteD(h.hitIndex).WriteI32(h.weaponID).WriteC(h.accessory).WriteC(h.extensions)
		}
	}
	if hasFlag(A.flag, matchudp.EvGrenadeHit) {
		num1 += matchudp.EvGrenadeHit
		n := int(C.c())
		hits := make([]grenadeHitInfo, 0, n)
		for i := 0; i < n; i++ {
			h := grenadeHitInfo{
				weaponID: C.d32(), accessory: C.c(), extensions: C.c(), boomInfo: C.uh(),
				objectID: C.uh(), hitInfo: C.ud(), playerPos: C.uhv(), firePos: C.uhv(),
				hitPos: C.uhv(), grenadesCount: C.uh(), deathType: C.c(),
			}
			h.hitEnum = int((h.hitInfo >> 17) & 7)
			if h.boomInfo > 0 {
				for k := 0; k < 18; k++ {
					if (h.boomInfo & (1 << k)) != 0 {
						h.boomPlayers = append(h.boomPlayers, k)
					}
				}
			}
			h.weaponClass = IDStatics(int(h.weaponID), 2)
			hits = append(hits, h)
		}
		var deaths []deathServerData
		if player != nil {
			num7 := -1
			weaponID := 0
			kept := hits[:0]
			for _, hit := range hits {
				v, ok := c.screenGrenadeHit(room, player, packet, hit)
				if !ok {
					continue
				}
				kept = append(kept, hit)
				damage := v
				objectID := int(hit.objectID)
				part := int((hit.hitInfo >> 11) & 63)
				weaponID = int(hit.weaponID)
				ht := int(hit.hitInfo & 3)
				switch ht {
				case objTypeUser:
					num7++
					victim := room.GetPlayer(objectID)
					if damage > 0 && victim != nil && player.respawnIsValid() && !victim.Dead && !victim.Immortal {
						team := teamCT
						if num7%2 == 0 {
							team = teamFR
						}
						if int(hit.deathType) == deathMEDICALKIT {
							victim.Life += damage
							victim.checkLifeValue()
						} else if int(hit.deathType) == deathBOOM && hit.weaponClass != classDino && (team == teamFR || team == teamCT) {
							damage = int(math.Ceil(float64(damage) / 2.7))
							c.simpleDeath(room, &deaths, &objs, player, victim, damage, weaponID, part, int(hit.deathType))
						} else {
							c.simpleDeath(room, &deaths, &objs, player, victim, damage, weaponID, part, int(hit.deathType))
						}
						if damage > 0 {
							if cfg.UseHitMarker {
								c.hitMarker(room, player, int(hit.deathType), hit.hitEnum, damage)
							}
							objs = append(objs, objectHitInfo{
								typ: 2, objID: victim.Slot, objLife: victim.Life, hitPart: part,
								killerSlot: player.Slot, position: halfSub(victim.Position, player.Position),
								deathType: int(hit.deathType), weaponID: weaponID,
							})
						}
					} else {
						kept = kept[:len(kept)-1]
					}
				case objTypeUserObject:
				case objTypeObject:
					oi := room.GetObject(objectID)
					var model *ObjectModel
					if oi != nil {
						model = oi.Model
					}
					if oi != nil && model != nil && model.Destroyable && oi.Life > 0 {
						oi.Life -= damage
						if oi.Life <= 0 {
							oi.Life = 0
							c.boomDeath(room, player, damage, weaponID, &deaths, &objs, hit.boomPlayers, hitPartALL, deathOBJECTEXPLOSION)
						}
						oi.DestroyState = model.checkDestroyState(oi.Life)
						c.sabotageDestroy(room, player, model, oi, damage)
						if damage > 0 {
							anim2 := 255
							if oi.Animation != nil {
								anim2 = oi.Animation.ID
							}
							syncID := 0
							if model.NeedSync {
								syncID = 1
							}
							objs = append(objs, objectHitInfo{
								typ: model.UpdateID, objID: oi.ID, objLife: oi.Life, killerSlot: int(A.slot),
								objSyncID: syncID, animID1: model.Animation, animID2: anim2,
								destroyState: oi.DestroyState, specialUse: c.duration(oi.UseDate),
							})
						}
					}
				}
			}
			hits = kept
			if len(deaths) > 0 {
				c.deathSync(room, player, 255, weaponID, deaths)
			}
		} else {
			hits = nil
		}
		S.WriteC(uint8(len(hits)))
		for _, h := range hits {
			S.WriteI32(h.weaponID).WriteC(h.accessory).WriteC(h.extensions).WriteH(h.boomInfo).WriteH(h.objectID).WriteD(h.hitInfo)
			writeHV(S, h.playerPos)
			writeHV(S, h.firePos)
			writeHV(S, h.hitPos)
			S.WriteH(h.grenadesCount).WriteC(h.deathType)
		}
	}
	if hasFlag(A.flag, matchudp.EvGetWeaponForHost) {
		num1 += matchudp.EvGetWeaponForHost
		S.WriteC(C.c()).WriteH(C.uh()).WriteH(C.uh()).WriteH(C.uh()).WriteC(C.c()).WriteI32(C.d32()).WriteC(C.c())
	}
	if hasFlag(A.flag, matchudp.EvFireDataOnObject) {
		num1 += matchudp.EvFireDataOnObject
		S.WriteC(C.c()).WriteC(C.c()).WriteC(C.c())
	}
	if hasFlag(A.flag, matchudp.EvFireNHitDataOnObject) {
		num1 += matchudp.EvFireNHitDataOnObject
		portal := C.uh()
		if player != nil && !player.Dead {
			c.portalPass(room, player, int(portal))
		}
		S.WriteH(portal)
	}
	if hasFlag(A.flag, matchudp.EvSeizeDataForClient) {
		num1 += matchudp.EvSeizeDataForClient
		S.WriteT(C.t()).WriteC(C.c())
	}
	if num1 != A.flag {
		c.log(fmt.Sprintf("PVP - Missing Flag Events: '%d' | '%d'", A.flag, A.flag-num1))
	}
	return objs, S
}

func (c *Core) syncInfo(room *RoomModel, objs *[]objectHitInfo, typ int) {
	if room.BotMode || !room.objectsIsValid() {
		return
	}
	d1 := c.duration(room.LastObjsSync)
	d2 := c.duration(room.LastPlayersSync)
	if d1 >= 0.5 && (typ&1) == 1 {
		room.LastObjsSync = c.now()
		for _, oi := range room.Objects {
			model := oi.Model
			if model != nil && ((model.Destroyable && oi.Life != model.Life) || model.NeedSync) {
				d3 := c.duration(oi.UseDate)
				anim := oi.Animation
				if anim != nil && anim.Duration > 0 && d3 >= anim.Duration {
					model.getAnim(c, anim.NextAnim, d3, anim.Duration, oi)
				}
				syncID := 0
				if model.NeedSync {
					syncID = 1
				}
				anim2 := 255
				if oi.Animation != nil {
					anim2 = oi.Animation.ID
				}
				*objs = append(*objs, objectHitInfo{
					typ: model.UpdateID, objSyncID: syncID, animID1: model.Animation, animID2: anim2,
					destroyState: oi.DestroyState, objID: model.ID, objLife: oi.Life, specialUse: d3,
				})
			}
		}
	}
	if d2 < 0.5 || (typ&2) != 2 {
		return
	}
	room.LastPlayersSync = c.now()
	for _, p := range room.Players {
		if !p.Immortal && (p.MaxLife != p.Life || p.Dead) {
			*objs = append(*objs, objectHitInfo{typ: 4, objID: p.Slot, objLife: p.Life})
		}
	}
}

func (c *Core) simpleDeath(room *RoomModel, deaths *[]deathServerData, objs *[]objectHitInfo, killer, victim *PlayerModel, damage, weaponID, part, deathType int) {
	victim.Life -= damage
	if victim.Life <= 0 {
		victim.Life = 0
		victim.Dead = true
		victim.LastDie = c.now()
	}
	c.addAssist(room, victim, killer, victim.Life)
	if victim.Life > 0 {
		victim.Dead = false
		*objs = append(*objs, objectHitInfo{typ: 5, objID: victim.Slot, killerSlot: killer.Slot, deathType: deathType, objLife: victim.Life, hitPart: part})
	} else {
		c.kill(room, deaths, victim, killer, deathType)
	}
}

func (c *Core) kill(room *RoomModel, deaths *[]deathServerData, victim, killer *PlayerModel, deathType int) {
	victim.Life = 0
	victim.Dead = true
	victim.LastDie = c.now()
	assist := c.getAssist(victim.Slot, room.RoomID)
	assistSlot := killer.Slot
	if assist != nil && assist.isAssist {
		assistSlot = assist.killer
	}
	c.removeAssist(assist)
	*deaths = append(*deaths, deathServerData{player: victim, deathType: deathType, assistSlot: assistSlot})
}

func (c *Core) boomDeath(room *RoomModel, killer *PlayerModel, damage, weaponID int, deaths *[]deathServerData, objs *[]objectHitInfo, boomPlayers []int, part, deathType int) {
	for _, b := range boomPlayers {
		p := room.GetPlayer(b)
		if p != nil && !p.Dead {
			c.kill(room, deaths, p, killer, deathType)
			if damage > 0 {
				if c.Cfg.UseHitMarker {
					c.hitMarker(room, killer, deathType, hitTypeNormal, damage)
				}
				*objs = append(*objs, objectHitInfo{
					typ: 2, objID: p.Slot, objLife: p.Life, hitPart: part,
					killerSlot: killer.Slot, position: halfSub(p.Position, killer.Position),
					deathType: deathType, weaponID: weaponID,
				})
			}
		}
	}
}

func (c *Core) sabotageDestroy(room *RoomModel, player *PlayerModel, model *ObjectModel, oi *ObjectInfo, damage int) {
	if model.UltraSync <= 0 || (room.RoomType != roomCondDestroy && room.RoomType != roomCondDefense) {
		return
	}
	if model.UltraSync == 1 || model.UltraSync == 3 {
		room.Bar1 = oi.Life
	} else if model.UltraSync == 2 || model.UltraSync == 4 {
		room.Bar2 = oi.Life
	}
	if player.Slot >= 0 && player.Slot < 18 {
		room.SlotDamage[player.Slot] += damage
	}
	if c.out != nil {
		us := 1
		if model.UltraSync == 4 {
			us = 2
		}
		sd := make([]int, 18)
		copy(sd, room.SlotDamage[:])
		c.out.Game(GameSyncOut{
			Type: "sabotage", Room: c.ref(room), Slot: player.Slot,
			Bar1: room.Bar1, Bar2: room.Bar2, UltraSync: us, Damage: damage, SlotDamage: sd,
		})
	}
}

func (c *Core) addAssist(room *RoomModel, victim, killer *PlayerModel, life int) {
	if killer.Slot == victim.Slot {
		return
	}
	c.assists = append(c.assists, &assistServerData{
		roomID: room.RoomID, killer: killer.Slot, victim: victim.Slot,
		isKiller: life <= 0, victimDead: life <= 0, isAssist: life > 0,
	})
}

func (c *Core) getAssist(victim, roomID int) *assistServerData {
	for _, a := range c.assists {
		if a.victim == victim && a.roomID == roomID {
			return a
		}
	}
	return nil
}

func (c *Core) removeAssist(target *assistServerData) bool {
	if target == nil {
		return false
	}
	for i, a := range c.assists {
		if a == target {
			c.assists = append(c.assists[:i], c.assists[i+1:]...)
			return true
		}
	}
	return false
}

func (c *Core) deathSync(room *RoomModel, killer *PlayerModel, objectID, weaponID int, deaths []deathServerData) {
	if c.out == nil {
		return
	}
	ds := make([]DeathEntry, 0, len(deaths))
	for _, d := range deaths {
		ds = append(ds, DeathEntry{
			Slot:        d.player.Slot,
			WeaponClass: IDStatics(weaponID, 2) & 0xff,
			DeathType:   d.deathType,
			Pos:         vecOf(d.player.Position),
			AssistSlot:  d.assistSlot & 0xff,
		})
	}
	c.out.Game(GameSyncOut{
		Type: "death", Room: c.ref(room), KillerSlot: killer.Slot, ObjectID: objectID & 0xff,
		WeaponID: weaponID, KillerPos: vecOf(killer.Position), Deaths: ds,
	})
}

func (c *Core) bombSync(room *RoomModel, player *PlayerModel, typ, bombArea int) {
	if typ == 0 {
		room.BombPosition = player.Position
	}
	if c.out != nil {
		c.out.Game(GameSyncOut{
			Type: "bomb", Room: c.ref(room), BombType: typ, Slot: player.Slot,
			BombArea: bombArea, Pos: vecOf(player.Position),
		})
	}
}

func (c *Core) hitMarker(room *RoomModel, player *PlayerModel, deathType, hitEnum, damage int) {
	if c.out != nil {
		c.out.Game(GameSyncOut{
			Type: "hitMarker", Room: c.ref(room), Slot: player.Slot,
			DeathType: deathType, HitEnum: hitEnum, Damage: damage,
		})
	}
}

func (c *Core) portalPass(room *RoomModel, player *PlayerModel, portal int) {
	if room.RoomType != roomCondBoss {
		return
	}
	player.Life = player.MaxLife
	if c.out != nil {
		c.out.Game(GameSyncOut{
			Type: "portal", Room: c.ref(room), Slot: player.Slot, Portal: portal & 0xff,
		})
	}
}

func (c *Core) RespawnSync(s RespawnSyncIn) {
	room := c.createOrGetRoom(s.UniqueRoomID, s.RoomSeed)
	if room == nil {
		return
	}
	if s.BarefistOnly != nil {
		room.BarefistOnly = *s.BarefistOnly
	}
	if s.LeaderSlot != nil {
		room.LeaderSlot = *s.LeaderSlot
	}
	c.resyncTick(room, s.StartTick, s.RoomSeed)
	player := room.GetActive(s.Slot)
	accountID := -1
	if s.AccountID != nil {
		accountID = *s.AccountID
	} else if player != nil {
		accountID = player.PlayerIDByUser
	}
	if player == nil || player.PlayerIDByUser != accountID {
		if player == nil {
			c.pendingRespawn[fmt.Sprintf("%d:%d:%d", room.UniqueRoomID, room.RoomSeed, s.Slot)] = s
		}
		return
	}
	player.PlayerIDBySrv = accountID
	if s.PlayerID > 0 {
		player.PlayerID = s.PlayerID
	}
	player.IsGM = s.IsGM
	player.LastPos = Half3{}
	player.LastPosAt = 0
	player.RespawnGraceUntil = c.now() + 2500
	player.RespawnBySrv = s.RespawnCount
	player.Integrity = false
	player.Dead = false
	if s.Round > room.ServerRound {
		room.ServerRound = s.Round
	}
	full := s.Type == 0 || s.Type == 2
	if full {
		if existing := c.getAssist(player.Slot, room.RoomID); existing != nil && c.removeAssist(existing) {
			kept := c.assists[:0]
			for _, a := range c.assists {
				if !(a.victim == player.Slot && a.roomID == room.RoomID) {
					kept = append(kept, a)
				}
			}
			c.assists = kept
		}
		var w WeaponsLoadout
		if s.Weapons != nil {
			w = *s.Weapons
		}
		player.PlantDuration = c.Cfg.PlantDuration
		player.DefuseDuration = c.Cfg.DefuseDuration
		player.Equip = &Equipment{
			WpnPrimary: w.Primary, WpnSecondary: w.Secondary, WpnMelee: w.Melee,
			WpnExplosive: w.Explosive, WpnSpecial: w.Special, Accessory: s.Accessory,
		}
		player.Loadout = c.loadoutOf(room, player.Equip)
		if s.C4SpeedKit {
			player.PlantDuration -= 2
			player.DefuseDuration -= 2
		}
		if !room.BotMode {
			if room.SourceToMap == -1 {
				c.roundResetRoomF1(room, s.Round)
			} else {
				c.roundResetRoomS1(room, s.Round)
			}
		}
		charaID := 0
		if s.CharaID != nil {
			charaID = *s.CharaID
		}
		if charaID == -1 {
			player.Immortal = true
		} else {
			player.Immortal = false
			baseHP := 100
			if hp, ok := c.data.CharaHP[charaID]; ok {
				baseHP = hp
			}
			player.MaxLife = baseHP + (baseHP*s.HPBonus)/100
			player.resetLife()
		}
	}
	if room.BotMode || s.Type == 2 || !room.objectsIsValid() {
		return
	}
	var objs []objectHitInfo
	for _, oi := range room.Objects {
		model := oi.Model
		if model != nil && ((s.Type != 2 && model.Destroyable && oi.Life != model.Life) || model.NeedSync) {
			syncID := 0
			if model.NeedSync {
				syncID = 1
			}
			anim2 := 255
			if oi.Animation != nil {
				anim2 = oi.Animation.ID
			}
			objs = append(objs, objectHitInfo{
				typ: 3, objSyncID: syncID, animID1: model.Animation, animID2: anim2,
				destroyState: oi.DestroyState, objID: model.ID, objLife: oi.Life, specialUse: c.duration(oi.UseDate),
			})
		}
	}
	for _, o := range room.Players {
		if o.Slot != s.Slot && o.accountIdIsValid() && !o.Immortal && o.StartTime != 0 && (o.MaxLife != o.Life || o.Dead) {
			objs = append(objs, objectHitInfo{typ: 4, objID: o.Slot, objLife: o.Life})
		}
	}
	if len(objs) > 0 {
		code := c.BaseWriteCode(4, eventsActionCode(objs), 255, float32(c.duration(room.StartTime)), uint8(s.Round), uint8(s.RespawnCount), 0, uint8(accountID))
		c.send(player.Client, code, true)
	}
}

func (c *Core) loadoutOf(room *RoomModel, e *Equipment) map[int]struct{} {
	lo := make(map[int]struct{})
	if c.Cfg.BarefistOnly || room.BarefistOnly {
		lo[BarefistID] = struct{}{}
		if e.WpnSpecial > 0 {
			lo[e.WpnSpecial] = struct{}{}
		}
		return lo
	}
	var def DefaultLoadout
	if c.data.DefaultLoadout != nil {
		def = *c.data.DefaultLoadout
	}
	pairs := [][2]int{
		{e.WpnPrimary, def.Primary},
		{e.WpnSecondary, def.Secondary},
		{e.WpnMelee, def.Melee},
		{e.WpnExplosive, def.Explosive},
		{e.WpnSpecial, 0},
	}
	for _, pair := range pairs {
		id := pair[0]
		if id <= 0 {
			id = pair[1]
		}
		c.addToLoadout(lo, id)
	}
	c.addToLoadout(lo, def.Melee)
	return lo
}

func (c *Core) RemovePlayerSync(uid, seed uint32, slot, typ int) {
	room := c.GetRoom(uid, seed)
	if room == nil {
		return
	}
	if typ == 0 {
		c.removeRoom(room)
	} else if p := room.GetPlayer(slot); p != nil {
		p.resetAllInfos(c.Cfg)
	}
}

func (c *Core) RoundSync(uid, seed uint32, round int, teamSwap bool) {
	room := c.GetRoom(uid, seed)
	if room == nil {
		return
	}
	room.ServerRound = round
	room.IsTeamSwap = teamSwap
}

func (c *Core) resyncTick(room *RoomModel, startTick int64, seed uint32) {
	if startTick <= room.LastStartTick {
		return
	}
	room.StartTime = startTick
	if room.LastStartTick > 0 {
		c.resetRoomInfo(room, seed)
	}
	room.LastStartTick = startTick
}

func (c *Core) resetRoomInfo(room *RoomModel, seed uint32) {
	for i := 0; i < 200; i++ {
		room.Objects[i] = &ObjectInfo{ID: i, Life: 100}
	}
	room.MapID = roomInfo(seed, 2)
	room.RoomType = roomInfo(seed, 0)
	room.Rule = roomInfo(seed, 1)
	room.SourceToMap = -1
	room.Map = nil
	room.LastRound = 0
	room.DropCounter = 0
	room.BotMode = false
	room.HasC4 = false
	room.IsTeamSwap = false
	room.ServerRound = 0
	room.ObjsSyncRound = 0
	room.LastObjsSync = 0
	room.LastPlayersSync = 0
	room.BombPosition = Half3{}
	room.Dropped = make(map[int]struct{})
}

func (c *Core) roundResetRoomF1(room *RoomModel, round int) bool {
	if room.LastRound == round {
		return false
	}
	now := c.now()
	room.LastRound = round
	room.HasC4 = false
	room.BombPosition = Half3{}
	room.DropCounter = 0
	room.ObjsSyncRound = 0
	room.SourceToMap = room.MapID
	if !room.BotMode {
		for _, p := range room.Players {
			p.Life = p.MaxLife
		}
		room.LastPlayersSync = now
		room.Map = c.getMap(room.MapID)
		if room.Map != nil {
			for _, om := range room.Map.Objects {
				if om.ID < 0 || om.ID >= len(room.Objects) {
					continue
				}
				oi := room.Objects[om.ID]
				oi.Life = om.Life
				if om.NoInstaSync {
					oi.Animation = &AnimModel{ID: 0, Duration: 0, NextAnim: 1}
					oi.UseDate = now
				} else {
					om.getRandomAnimation(c, room, oi)
				}
				oi.Model = om
				oi.DestroyState = 0
				if om.UltraSync == 1 || om.UltraSync == 3 {
					room.Bar1 = om.Life
					room.Default1 = room.Bar1
				} else if om.UltraSync == 2 || om.UltraSync == 4 {
					room.Bar2 = om.Life
					room.Default2 = room.Bar2
				}
			}
		}
		room.LastObjsSync = now
		room.ObjsSyncRound = round
	}
	return true
}

func (c *Core) roundResetRoomS1(room *RoomModel, round int) bool {
	if room.LastRound == round {
		return false
	}
	room.LastRound = round
	for i := range room.SlotDamage {
		room.SlotDamage[i] = 0
	}
	room.HasC4 = false
	room.DropCounter = 0
	room.BombPosition = Half3{}
	if !room.BotMode {
		for _, p := range room.Players {
			p.Life = p.MaxLife
		}
		now := c.now()
		room.LastPlayersSync = now
		for _, oi := range room.Objects {
			model := oi.Model
			if model == nil {
				continue
			}
			oi.Life = model.Life
			if !model.NoInstaSync {
				model.getRandomAnimation(c, room, oi)
			} else {
				oi.Animation = &AnimModel{ID: 0, Duration: 0, NextAnim: 1}
				oi.UseDate = now
			}
			oi.DestroyState = 0
		}
		room.LastObjsSync = now
		room.ObjsSyncRound = round
		if room.RoomType == roomCondDestroy || room.RoomType == roomCondDefense {
			room.Bar1 = room.Default1
			room.Bar2 = room.Default2
		}
	}
	return true
}

func (c *Core) getMap(id int) *MapModel {
	if m, ok := c.maps[id]; ok {
		return m
	}
	d, ok := c.data.Maps[id]
	var m *MapModel
	if ok {
		m = &MapModel{ID: id}
		for _, b := range d.Bombs {
			m.Bombs = append(m.Bombs, BombPoint{
				Position:   half3Of(float32(b[0]), float32(b[1]), float32(b[2])),
				EveryWhere: b[0] == 0 && b[1] == 0 && b[2] == 0,
			})
		}
		for _, o := range d.Objects {
			om := &ObjectModel{
				ID:        o.ID,
				Life:      o.Life,
				Animation: o.Animation,
				UpdateID:  1,
				NeedSync:  o.NeedSync,
				Effects:   append([]EffectData(nil), o.Effects...),
			}
			if om.Life > -1 {
				om.Destroyable = true
			}
			if om.Animation > 255 {
				switch om.Animation {
				case 256:
					om.UltraSync = 1
				case 257:
					om.UltraSync = 2
				case 258:
					om.UltraSync = 3
				case 259:
					om.UltraSync = 4
				}
				om.Animation = 255
			}
			for _, a := range o.Anims {
				if a.ID == 0 {
					om.NoInstaSync = true
				}
				if a.ID != 255 {
					om.UpdateID = 3
				}
				om.Animations = append(om.Animations, AnimModel{
					ID: a.ID, Duration: a.Duration, NextAnim: a.Next,
					OtherObj: a.OtherObj, OtherAnim: a.OtherAnim,
				})
			}
			m.Objects = append(m.Objects, om)
		}
	}
	c.maps[id] = m
	return m
}

func (om *ObjectModel) checkDestroyState(life int) int {
	for i := len(om.Effects) - 1; i >= 0; i-- {
		if om.Effects[i].Life >= life {
			return om.Effects[i].ID
		}
	}
	return 0
}

func (om *ObjectModel) getRandomAnimation(c *Core, room *RoomModel, obj *ObjectInfo) int {
	if om.NeedSync && len(om.Animations) > 0 {
		a := om.Animations[int(math.Floor(c.random()*float64(len(om.Animations))))]
		obj.Animation = &a
		obj.UseDate = c.now()
		if a.OtherObj > 0 && a.OtherObj < len(room.Objects) {
			om.getAnim(c, a.OtherAnim, 0, 0, room.Objects[a.OtherObj])
		}
		return a.ID
	}
	obj.Animation = nil
	return 255
}

func (om *ObjectModel) getAnim(c *Core, animID int, t, duration float64, obj *ObjectInfo) {
	if animID == 255 || obj == nil || obj.Model == nil || len(obj.Model.Animations) == 0 {
		return
	}
	for _, a := range obj.Model.Animations {
		if a.ID == animID {
			cp := a
			obj.Animation = &cp
			t -= duration
			obj.UseDate = c.now() - int64(t*1000.0)
			break
		}
	}
}

func (c *Core) BaseWriteCode(opcode uint8, actions []byte, slot uint8, pktTime float32, round, respawn, roundNumber, accountID uint8) []byte {
	if len(actions) == 0 {
		return []byte{}
	}
	var key1 [4]byte
	binary.LittleEndian.PutUint32(key1[:], math.Float32bits(pktTime))
	var rand7 [7]byte
	if c.cipherBytes != nil {
		copy(rand7[:], c.cipherBytes())
	} else {
		var b8 [8]byte
		binary.LittleEndian.PutUint64(b8[:], c.fastRng.Uint64())
		copy(rand7[:], b8[:7])
	}
	padLen := matchudp.Udp121PadLen(len(actions))
	blobLen := 4 + len(actions) + padLen
	length := uint16(25 + blobLen)
	out := make([]byte, int(length))
	key2 := matchudp.Udp121EncryptS2CTo(out[25:], actions, key1, rand7)
	matchudp.BitwiseEncryptInPlace(out[25:], (int(length)%6)+1)
	out[0] = opcode
	out[1] = slot
	copy(out[2:6], key1[:])
	out[6] = round
	binary.LittleEndian.PutUint16(out[7:9], length)
	out[9] = respawn
	out[10] = roundNumber
	out[11] = accountID
	out[12] = 0
	binary.LittleEndian.PutUint32(out[13:17], key2)
	binary.LittleEndian.PutUint32(out[17:21], 0)
	binary.LittleEndian.PutUint32(out[21:25], 0)
	return out
}

type hitDataInfo struct {
	startBullet Half3
	endBullet   Half3
	bulletPos   Half3
	boomInfo    uint16
	objectID    uint16
	hitIndex    uint32
	weaponID    int32
	accessory   uint8
	extensions  uint8
	hitEnum     int
	boomPlayers []int
	weaponClass int
}

type grenadeHitInfo struct {
	weaponID      int32
	accessory     uint8
	extensions    uint8
	boomInfo      uint16
	objectID      uint16
	hitInfo       uint32
	playerPos     Half3
	firePos       Half3
	hitPos        Half3
	grenadesCount uint16
	deathType     uint8
	hitEnum       int
	boomPlayers   []int
	weaponClass   int
}

type dropInfo struct {
	ammoPrin   uint16
	ammoDual   uint16
	ammoTotal  uint16
	unk1       uint16
	unk2       uint16
	unk3       uint16
	flags      uint8
	weaponID   int32
	accessory  uint8
	extensions uint8
}

func readDropInfo(C *syncReader) dropInfo {
	return dropInfo{
		ammoPrin: C.uh(), ammoDual: C.uh(), ammoTotal: C.uh(),
		unk1: C.uh(), unk2: C.uh(), unk3: C.uh(),
		flags: C.c(), weaponID: C.d32(), accessory: C.c(), extensions: C.c(),
	}
}

func writeDropInfo(S *matchudp.Writer, d dropInfo, cfg MatchConfig, flags uint8) {
	if cfg.UseMaxAmmoInDrop {
		S.WriteH(0xffff).WriteH(d.ammoDual).WriteH(10000)
	} else {
		S.WriteH(d.ammoPrin).WriteH(d.ammoDual).WriteH(d.ammoTotal)
	}
	S.WriteH(d.unk1).WriteH(d.unk2).WriteH(d.unk3).WriteC(flags).WriteI32(d.weaponID).WriteC(d.accessory).WriteC(d.extensions)
}

func swappedTeam(p *PlayerModel, room *RoomModel) int {
	if room.IsTeamSwap {
		if p.Team == teamFR {
			return teamCT
		}
		return teamFR
	}
	return p.Team
}

func eventsActionCode(objs []objectHitInfo) []byte {
	w := matchudp.AcquireWriter(len(objs) * 20)
	writeEventsActionCode(w, objs)
	out := w.Bytes()
	matchudp.ReleaseWriter(w)
	return out
}

func writeEventsActionCode(w *matchudp.Writer, objs []objectHitInfo) {
	for _, o := range objs {
		if o.typ != 1 {
			switch o.typ {
			case 2:
				length := uint16(11)
				ev := matchudp.EvHpSync
				if o.objLife == 0 {
					length += 13
					ev |= matchudp.EvGetWeaponForHost
				}
				w.WriteH(length).WriteH(uint16(o.objID)).WriteC(0).WriteD(ev).WriteH(uint16(o.objLife))
				if hasFlag(ev, matchudp.EvGetWeaponForHost) {
					w.WriteC(uint8(o.deathType)).WriteC(uint8(o.killerSlot))
					writeHV(w, o.position)
					w.WriteD(0).WriteC(uint8(o.hitPart))
				}
			case 3:
				if o.objSyncID != 0 {
					w.WriteH(14).WriteH(uint16(o.objID)).WriteC(12).WriteC(uint8(o.destroyState)).
						WriteH(uint16(o.objLife)).WriteT(float32(o.specialUse)).WriteC(uint8(o.animID1)).WriteC(uint8(o.animID2))
				} else {
					dead := uint8(0)
					if o.objLife == 0 {
						dead = 1
					}
					w.WriteH(8).WriteH(uint16(o.objID)).WriteC(9).WriteH(1).WriteC(dead)
				}
			case 4:
				w.WriteH(11).WriteH(uint16(o.objID)).WriteC(8).WriteD(8).WriteH(uint16(o.objLife))
			case 5:
				w.WriteH(12).WriteH(uint16(o.objID)).WriteC(0).WriteD(0x40000000).
					WriteC(uint8(o.deathType * 16)).WriteC(uint8(o.hitPart)).WriteC(uint8(o.killerSlot))
			case 6:
				w.WriteH(15).WriteH(uint16(o.objID)).WriteC(0).WriteD(0x04000000).
					WriteI32(int32(o.weaponID)).WriteC(uint8(o.accessory)).WriteC(uint8(o.extensions))
			}
		} else if o.objSyncID != 0 {
			w.WriteH(13).WriteH(uint16(o.objID)).WriteC(6).WriteH(uint16(o.objLife)).
				WriteC(uint8(o.animID1)).WriteC(uint8(o.animID2)).WriteT(float32(o.specialUse))
		} else {
			w.WriteH(10).WriteH(uint16(o.objID)).WriteC(3).WriteH(6).WriteH(uint16(o.objLife)).WriteC(uint8(o.killerSlot))
		}
	}
}
