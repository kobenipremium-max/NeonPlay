package game

import (
	"context"
	"fmt"
	"math/rand"
	"runtime"
	"sync"
	"time"

	"pb-go/internal/shared"
)

const (
	botBasePlayerID = int64(900001)
	botTickInterval = 2 * time.Second
)

var proClanTags = []string{
	"RRQ", "EVOS", "BTR", "ONIC", "NXL", "XCN", "AURA", "AE",
	"DG", "GEEK", "BOOM", "PRX", "T1", "IDN", "KINGS", "ELITE",
	"GARUDA", "DELTA", "VIPER", "NOVA",
}

var proHandles = []string{
	"Vyn", "Kage", "Zuxxy", "Sanz", "Sys", "Hades", "Rex", "Putar",
	"Maut", "Raze", "Kuro", "Zero", "Blaze", "Valk", "Fury", "Nero",
	"Cobra", "Razor", "Apex", "Rival", "Ghost", "Nova", "Sniper", "Rush",
	"Mamba", "Tyson", "Wick", "Alucard", "Ryu", "Kael", "Bara", "Raka",
	"Dimas", "Bayu", "Rizky", "Fajar", "Zaki", "Aldi", "Rama", "Gibran",
}

type botMapSpec struct {
	MapID int
	Name  string
}

var proDeathmatchMaps = []botMapSpec{
	{4, "M. Station"},
	{7, "Burning Hall"},
	{2, "Red Rock"},
	{3, "Old Library"},
	{12, "Down Town"},
	{1, "Port Acaba"},
	{5, "Midnight Zone"},
	{11, "Eastern Road"},
	{20, "Desert Camp"},
	{23, "Supply Base"},
	{36, "Metro"},
	{22, "Face Rock"},
	{29, "Two Towers"},
	{69, "Battle Ship"},
}

var proBombMaps = []botMapSpec{
	{12, "Down Town"},
	{13, "Luxville"},
	{14, "Blow City"},
	{15, "Storm Tube"},
	{19, "Sentry Base"},
	{24, "Sand Storm"},
	{25, "Shopping Center"},
	{43, "Out Post"},
	{44, "Hospital"},
	{45, "Down Town II"},
	{46, "Cargo Ship"},
	{47, "Airport"},
	{48, "Safe House"},
}

var proPopularMaps = proDeathmatchMaps

var proDmRoomTitles = []string{
	"M. Station Gas 8v8",
	"Burning Hall No Baper",
	"Red Rock Full Cash",
	"Publik Santai | Auto Gas",
	"Adu Aim Kepala + SG",
	"Scrim Clan Pro Lobby",
	"Pemanasan Turnamen PB",
	"Latihan Mekanik Pro",
	"No Cheater | Gas Terus",
	"Full Cash Room | Masuk!",
	"Sniper Only Pro",
	"Shotgun M1887 Only",
}

var proBombRoomTitles = []string{
	"Luxville Bomb 5v5 Pro",
	"Downtown Bomb Scrim",
	"Blow City No Baper",
	"Midtown Bomb Tournament",
	"Sand Storm 5v5 Gas",
	"Safe House Pro Bomb",
	"Storm Tube Competitive",
}

type SimChannelStat struct {
	ServerID int `json:"serverId"`
	Channel  int `json:"channelId"`
	Players  int `json:"players"`
	Lobby    int `json:"lobby"`
	Rooms    int `json:"rooms"`
}

type SimStatsInfo struct {
	Enabled      bool             `json:"enabled"`
	BotPlayers   int              `json:"botPlayers"`
	RealPlayers  int              `json:"realPlayers"`
	TotalOnline  int              `json:"totalOnline"`
	ActiveRooms  int              `json:"activeRooms"`
	BattleRooms  int              `json:"battleRooms"`
	WaitingRooms int              `json:"waitingRooms"`
	Goroutines   int              `json:"goroutines"`
	NumCPU       int              `json:"numCpu"`
	HeapAllocMB  float64          `json:"heapAllocMb"`
	SysMemMB     float64          `json:"sysMemMb"`
	NumGC        uint32           `json:"numGc"`
	Channels     []SimChannelStat `json:"channels"`
}

type BotSim struct {
	mgr   *Manager
	rng   *rand.Rand
	mu    sync.Mutex
	bots  []*shared.Account
	byCh  map[string][]*shared.Account
	rooms map[uint32]*botRoomMeta
}

type botRoomMeta struct {
	chKey     string
	startedAt time.Time
}

func (m *Manager) StartBotSim(ctx context.Context, count int) *BotSim {
	if count <= 0 {
		return nil
	}
	sim := &BotSim{
		mgr:   m,
		rng:   rand.New(rand.NewSource(time.Now().UnixNano())),
		byCh:  make(map[string][]*shared.Account),
		rooms: make(map[uint32]*botRoomMeta),
	}

	type targetSpec struct {
		serverID int
		chID     int
		weight   int
	}
	var targets []targetSpec
	totalWeight := 0

	m.mu.RLock()
	// Concentrate simulated bots into the 3 public active channels:
	// 0 (PC), 5 (Mobile), 9 (Cross-Play). Fall back to all non-clan channels when running minimal test configs.
	var activeSrv1 []*ChannelModel
	for _, ch := range m.channels[1] {
		if ch == nil || ch.Type == 4 {
			continue
		}
		if ch.ID == 0 || ch.ID == 5 || ch.ID == 9 {
			activeSrv1 = append(activeSrv1, ch)
		}
	}
	if len(activeSrv1) < 2 {
		activeSrv1 = nil
		for _, ch := range m.channels[1] {
			if ch != nil && ch.Type != 4 {
				activeSrv1 = append(activeSrv1, ch)
			}
		}
	}
	for _, ch := range activeSrv1 {
		w := 100
		targets = append(targets, targetSpec{1, ch.ID, w})
		totalWeight += w
	}
	for _, ch := range m.channels[2] {
		if ch == nil || ch.Type == 4 || ch.ID >= 5 {
			continue
		}
		w := 100
		targets = append(targets, targetSpec{2, ch.ID, w})
		totalWeight += w
	}
	// Fallback for test setups that only mount server 1 or different channel IDs
	if len(targets) == 0 {
		for sid, chs := range m.channels {
			for _, ch := range chs {
				if ch != nil {
					targets = append(targets, targetSpec{sid, ch.ID, 30})
					totalWeight += 30
				}
			}
		}
	}
	m.mu.RUnlock()

	if len(targets) == 0 || totalWeight == 0 {
		return nil
	}

	// Distribute `count` across all target channels weighted by `weight`.
	alloc := make([]int, len(targets))
	assigned := 0
	for i, t := range targets {
		n := (count * t.weight) / totalWeight
		alloc[i] = n
		assigned += n
	}
	for i := 0; assigned < count; i = (i + 1) % len(targets) {
		alloc[i]++
		assigned++
	}
	usedNick := make(map[string]bool, count)

	primaryWeapons := []int{
		103063, // AUG A3 ESports
		103147, // AUG A3 Inferno
		103148, // AUG A3 PBNC5
		103251, // AUG A3 Sakura
		103279, // AUG A3 Alien
		103226, // SC-2010 Medical
		118065, // OA-93 Cobra
		104227, // P90 Ext Basketball
		105118, // Cheytac M200 Dark-Days
		105123, // Tactilite T2
		105033, // L115A1 ESports
		106005, // M1887
	}
	secondaryWeapons := []int{202003, 202004, 201001}
	meleeWeapons := []int{301051, 301149, 301017, 301004}
	charRed := []int{601005, 601007, 601024, 601038, 601068, 601032}
	charBlue := []int{602009, 602008, 602011, 602034, 602039, 602067, 602035}
	headMasks := []int{700197, 700168, 700167, 700154, 700153, 700152, 700180, 700206, 700122, 700128}
	faceMasks := []int{800019, 800020, 800022, 800032}
	berets := []int{2700001, 2700008, 2700012, 2700020, 2700021, 2700024}

	now := time.Now()
	botIdx := 0

	m.mu.Lock()
	for ti, t := range targets {
		ch := m.getChannelLocked(t.serverID, t.chID)
		if ch == nil {
			continue
		}
		key := fmt.Sprintf("%d:%d", t.serverID, t.chID)
		for k := 0; k < alloc[ti]; k++ {
			idx := botIdx
			botIdx++
			pid := botBasePlayerID + int64(idx)
			sid := uint32(900001 + idx)

			nick := ""
			for attempt := 0; attempt < 20; attempt++ {
				tag := proClanTags[(idx+attempt)%len(proClanTags)]
				hdl := proHandles[(idx*7+attempt*13)%len(proHandles)]
				cand := fmt.Sprintf("%s_%s%02d", tag, hdl, (idx+attempt)%100)
				if len(cand) > 16 {
					cand = cand[:16]
				}
				if !usedNick[cand] {
					nick = cand
					usedNick[cand] = true
					break
				}
			}
			if nick == "" {
				nick = fmt.Sprintf("PRO_PB%04d", idx+1)
			}

			acc := shared.NewAccount(now)
			acc.PlayerID = pid
			acc.SessionID = sid
			acc.Username = fmt.Sprintf("botsim_%04d", idx+1)
			acc.Nickname = nick
			acc.Rank = 20 + sim.rng.Intn(31) // Rank 20..50 (Major to General)
			acc.Exp = 150000 + sim.rng.Intn(2500000)
			acc.Gold = 50000 + sim.rng.Intn(500000)
			acc.Cash = 10000 + sim.rng.Intn(100000)
			acc.ServerID = t.serverID
			acc.ChannelID = t.chID
			acc.SlotID = -1
			acc.IsOnline = true
			acc.IsBotSim = true
			if idx%4 != 0 {
				acc.NickColor = (idx % 7) + 1
			}
			if idx%5 < 3 {
				acc.CafePC = 1 + (idx % 2)
			}
			acc.Clan = shared.DefaultClanModel()
			acc.Clan.Name = proClanTags[idx%len(proClanTags)] + " PRO"
			acc.Equipment.WeaponPrimary = primaryWeapons[idx%len(primaryWeapons)]
			acc.Equipment.WeaponSecondary = secondaryWeapons[idx%len(secondaryWeapons)]
			acc.Equipment.WeaponMelee = meleeWeapons[idx%len(meleeWeapons)]
			acc.Equipment.WeaponExplosive = 407001
			acc.Equipment.WeaponSpecial = 508001
			acc.Equipment.CharaRedID = charRed[idx%len(charRed)]
			acc.Equipment.CharaBlueID = charBlue[idx%len(charBlue)]
			if idx%10 < 7 {
				acc.Equipment.PartHead = headMasks[idx%len(headMasks)]
			} else {
				acc.Equipment.PartFace = faceMasks[idx%len(faceMasks)]
			}
			if idx%20 < 13 {
				acc.Equipment.BeretItem = berets[idx%len(berets)]
			}
			acc.Status.ServerID = uint8(t.serverID & 0xff)
			acc.Status.ChannelID = uint8(t.chID & 0xff)
			acc.Status.RoomID = 255

			m.accounts[pid] = acc
			sim.bots = append(sim.bots, acc)
			sim.byCh[key] = append(sim.byCh[key], acc)
			ch.AddPlayer(&PlayerSession{SessionID: sid, PlayerID: pid}, acc)
		}
	}
	m.botSim = sim
	m.mu.Unlock()

	sim.step()
	sim.step()
	go sim.loop(ctx)

	m.Logger.Printf("[pb-botsim] spawned %d Pro/Expert bot players across %d channels", len(sim.bots), len(sim.byCh))
	return sim
}

func (m *Manager) getChannelLocked(serverID, channelID int) *ChannelModel {
	for _, ch := range m.channels[serverID] {
		if ch != nil && ch.ID == channelID {
			return ch
		}
	}
	return nil
}

func (s *BotSim) loop(ctx context.Context) {
	t := time.NewTicker(botTickInterval)
	defer t.Stop()
	for {
		select {
		case <-ctx.Done():
			return
		case <-t.C:
			s.step()
		}
	}
}

func roomHasRealHumanLocked(r *RoomModel) bool {
	for _, sl := range r.Slots {
		if sl == nil || sl.PlayerID <= 0 {
			continue
		}
		if a := r.Svc.GetAccount(sl.PlayerID); a != nil && !a.IsBotSim {
			return true
		}
	}
	return false
}

type SimBotRosterEntry struct {
	Slot int    `json:"slot"`
	Team int    `json:"team"`
	Name string `json:"name"`
}

func simBotRosterLocked(r *RoomModel, myTeam int) (allyBots, enemyBots int, roster []SimBotRosterEntry) {
	if r == nil || r.Svc == nil {
		return 0, 0, nil
	}
	for _, sl := range r.Slots {
		if sl == nil || sl.ID < 0 || sl.ID >= 16 || sl.PlayerID <= 0 || sl.State < SlotStateNORMAL {
			continue
		}
		if a := r.Svc.GetAccount(sl.PlayerID); a != nil && a.IsBotSim {
			if sl.Team == myTeam {
				allyBots++
			} else {
				enemyBots++
			}
			roster = append(roster, SimBotRosterEntry{
				Slot: sl.ID,
				Team: sl.Team,
				Name: a.Nickname,
			})
		}
	}
	return allyBots, enemyBots, roster
}

func simBotCountsLocked(r *RoomModel, myTeam int) (allyBots, enemyBots int) {
	allyBots, enemyBots, _ = simBotRosterLocked(r, myTeam)
	return allyBots, enemyBots
}

func simBotReadyCountsLocked(r *RoomModel, leaderTeam int) (allyReady, enemyReady int) {
	if r == nil || r.Svc == nil {
		return 0, 0
	}
	for _, sl := range r.Slots {
		if sl == nil || sl.ID >= 16 || sl.PlayerID <= 0 || sl.State != SlotStateREADY {
			continue
		}
		if a := r.Svc.GetAccount(sl.PlayerID); a != nil && a.IsBotSim {
			if sl.Team == leaderTeam {
				allyReady++
			} else {
				enemyReady++
			}
		}
	}
	return allyReady, enemyReady
}

func (s *BotSim) desiredRoomsFor(ch *ChannelModel) int {
	if ch.ServerID == 1 {
		return 5
	}
	return 3
}

func (s *BotSim) step() {
	s.mu.Lock()
	defer s.mu.Unlock()

	now := time.Now()
	s.mgr.mu.RLock()
	var chs []*ChannelModel
	for _, list := range s.mgr.channels {
		chs = append(chs, list...)
	}
	s.mgr.mu.RUnlock()

	for _, ch := range chs {
		if ch == nil || ch.Type == 4 {
			continue
		}
		key := fmt.Sprintf("%d:%d", ch.ServerID, ch.ID)
		pool := s.byCh[key]
		if len(pool) == 0 {
			continue
		}

		// Gather idle bots in this channel
		var idle []*shared.Account
		for _, b := range pool {
			b.Mu.Lock()
			inRoom := b.Room != nil || b.SlotID >= 0
			b.Mu.Unlock()
			if !inRoom {
				idle = append(idle, b)
			}
		}

		rooms := ch.RoomsSnapshot()

		// 1. Prioritize auto-joining & auto-readying pro bots into open human rooms first
		for _, rm := range rooms {
			if rm == nil {
				continue
			}
			rm.Mu.Lock()
			if rm.Destroyed || !roomHasRealHumanLocked(rm) {
				rm.Mu.Unlock()
				continue
			}
			cnt := rm.GetCountPlayers()
			// Human room without password in READY state (not Clan War): auto-join & auto-ready pro bots!
			if rm.Password == "" && rm.State == RoomStateREADY && rm.ChannelType != 4 && rm.RoomType != RoomCondTutorial && rm.RoomType != RoomCondAce {
				if rm.IsBotMode() {
					// AI Challenge: bots join leader's team up to team capacity (4..8)
					capTeam := rm.CountMaxSlots / 2
					if capTeam < 4 {
						capTeam = 4
					} else if capTeam > 8 {
						capTeam = 8
					}
					joinTeam := TeamFR
					if rm.Leader >= 0 && rm.Leader < len(rm.Slots) && rm.Slots[rm.Leader].PlayerID > 0 {
						joinTeam = rm.Slots[rm.Leader].Team
					}
					added := false
					for j := 0; j < 2 && cnt < capTeam && len(idle) > 0; j++ {
						bot := idle[len(idle)-1]
						idle = idle[:len(idle)-1]
						if slot := rm.AddPlayer(bot, joinTeam); slot >= 0 {
							rm.Slots[slot].State = SlotStateREADY
							rm.SendAboutSlot(slot, SlotOneInfoAck(bot, rm), rm.GetAllPlayersExceptPid(bot.PlayerID))
							cnt++
							added = true
						}
					}
					if added {
						rm.UpdateSlotsInfo()
					}
				} else {
					// Normal PvP modes (Deathmatch / Bomb / Elimination / Sniper / etc.):
					// fill both teams with auto-ready Expert bots up to room max capacity (e.g. 16/16)
					capPlayers := rm.CountMaxSlots
					if capPlayers <= 0 || capPlayers > 16 {
						capPlayers = 16
					}
					targetCap := capPlayers
					if cnt < targetCap && len(idle) > 0 {
						addN := 4
						if targetCap-cnt < addN {
							addN = targetCap - cnt
						}
						if len(idle) < addN {
							addN = len(idle)
						}
						added := false
						for j := 0; j < addN; j++ {
							frCnt, ctCnt := 0, 0
							for _, sl := range rm.Slots {
								if sl != nil && sl.ID < 16 && sl.PlayerID > 0 {
									if sl.Team == TeamFR {
										frCnt++
									} else {
										ctCnt++
									}
								}
							}
							joinTeam := TeamCT
							if frCnt < ctCnt {
								joinTeam = TeamFR
							}
							bot := idle[len(idle)-1]
							idle = idle[:len(idle)-1]
							slot := rm.AddPlayer(bot, joinTeam)
							if slot < 0 {
								slot = rm.AddPlayer(bot, -1)
							}
							if slot >= 0 {
								rm.Slots[slot].State = SlotStateREADY
								rm.SendAboutSlot(slot, SlotOneInfoAck(bot, rm), rm.GetAllPlayersExceptPid(bot.PlayerID))
								added = true
							}
						}
						if added {
							rm.UpdateSlotsInfo()
						}
					}
				}
			}
			rm.Mu.Unlock()
		}

		// 2. Advance existing pure-bot PvP rooms
		botRooms := 0
		for _, rm := range rooms {
			if rm == nil {
				continue
			}
			rm.Mu.Lock()
			if rm.Destroyed || roomHasRealHumanLocked(rm) {
				rm.Mu.Unlock()
				continue
			}
			cnt := rm.GetCountPlayers()

			// Pure bot PvP room (bot vs bot on both teams, running continuously)
			botRooms++
			if cnt == 0 {
				rm.Mu.Unlock()
				continue
			}

			// Keep 8..10 bots in pure-bot PvP rooms while reserving ample idle lobby bots (>=25)
			// so humans creating rooms always get auto-joined immediately.
			maxCap := rm.CountMaxSlots
			if maxCap <= 0 || maxCap > 16 {
				maxCap = 16
			}
			wantBots := 8 + int(rm.RoomID%3)
			if wantBots > maxCap-2 {
				wantBots = maxCap - 2
			}
			if wantBots < 4 {
				wantBots = 4
			}
			if rm.State == RoomStateREADY && cnt < wantBots && len(idle) > 25 {
				need := wantBots - cnt
				if need > len(idle) {
					need = len(idle)
				}
				if need > 4 {
					need = 4
				}
				for j := 0; j < need; j++ {
					frCnt, ctCnt := 0, 0
					for _, sl := range rm.Slots {
						if sl != nil && sl.ID < 16 && sl.PlayerID > 0 {
							if sl.Team == TeamFR {
								frCnt++
							} else {
								ctCnt++
							}
						}
					}
					joinTeam := TeamCT
					if frCnt <= ctCnt {
						joinTeam = TeamFR
					}
					if rm.IsBotMode() {
						joinTeam = TeamFR
					}
					bot := idle[len(idle)-1]
					idle = idle[:len(idle)-1]
					if slot := rm.AddPlayer(bot, joinTeam); slot >= 0 {
						rm.Slots[slot].State = SlotStateREADY
					}
				}
				cnt = rm.GetCountPlayers()
			}

			meta := s.rooms[rm.UniqueRoomID]
			if meta == nil {
				meta = &botRoomMeta{chKey: key, startedAt: now}
				s.rooms[rm.UniqueRoomID] = meta
			}

			if rm.State == RoomStateREADY && cnt >= 4 && rm.RoomID%4 != 0 {
				// Start autonomous bot-vs-bot match on ~75% of bot rooms; ~25% stay Waiting
				rm.State = RoomStateBATTLE
				rm.FrKills = 0
				rm.CtKills = 0
				rm.FrRounds = 0
				rm.CtRounds = 0
				rm.StartTick = now.UnixMilli()*10000 + 621355968000000000
				meta.startedAt = now
				for _, sl := range rm.Slots {
					if sl != nil && sl.PlayerID > 0 {
						sl.State = SlotStateBATTLE
					}
				}
				rm.Mu.Unlock()
				continue
			}

			if rm.State == RoomStateBATTLE {
				elapsed := now.Sub(meta.startedAt)
				done := false
				if rm.RoomType == RoomCondBomb || rm.RoomType == RoomCondAnnihilation {
					// Round-based PvP progression (~1 round every ~14-20s)
					if s.rng.Intn(7) == 0 {
						if s.rng.Intn(2) == 0 {
							rm.FrRounds++
						} else {
							rm.CtRounds++
						}
					}
					rm.FrKills += s.rng.Intn(2)
					rm.CtKills += s.rng.Intn(2)
					if rm.FrRounds >= 5 || rm.CtRounds >= 5 || elapsed >= 4*time.Minute {
						done = true
					}
				} else {
					rm.FrKills += 1 + s.rng.Intn(3)
					rm.CtKills += 1 + s.rng.Intn(3)
					if rm.FrKills >= 80 || rm.CtKills >= 80 || elapsed >= 4*time.Minute {
						done = true
					}
				}
				if done {
					// Finish match: reset scores, rotate matching map, cycle 1-2 bots back to lobby
					rm.State = RoomStateREADY
					rm.FrKills = 0
					rm.CtKills = 0
					rm.FrRounds = 0
					rm.CtRounds = 0
					rm.StartTick = 0
					mp := proDeathmatchMaps[s.rng.Intn(len(proDeathmatchMaps))]
					if rm.RoomType == RoomCondBomb {
						mp = proBombMaps[s.rng.Intn(len(proBombMaps))]
					}
					rm.MapID = mp.MapID
					rm.MapName = mp.Name
					rm.AILevel = 8 + s.rng.Intn(2) // Lv8-9 hint for balanced PvP bots
					released := 0
					for _, sl := range rm.Slots {
						if sl == nil || sl.PlayerID <= 0 {
							continue
						}
						if sl.ID != rm.Leader && released < 2 && s.rng.Intn(3) == 0 {
							if a := s.mgr.GetAccount(sl.PlayerID); a != nil && a.IsBotSim {
								sl.ResetSlot()
								sl.PlayerID = 0
								sl.Equipment = nil
								sl.State = SlotStateEMPTY
								a.Room = nil
								a.SlotID = -1
								a.Status.RoomID = 255
								ch.AddToLobby(a)
								released++
								continue
							}
						}
						if sl.ID == rm.Leader {
							sl.State = SlotStateNORMAL
						} else {
							sl.State = SlotStateREADY
						}
					}
				}
			}
			rm.Mu.Unlock()
		}

		// 3. Create additional Expert/Pro PvP rooms (3-5 per channel, keeping majority of bots idle in lobby)
		wantRooms := s.desiredRoomsFor(ch)
		for botRooms < wantRooms && len(idle) >= 30 {
			leader := idle[len(idle)-1]
			idle = idle[:len(idle)-1]

			ch.Mu.Lock()
			roomID := ch.NextFreeRoomIDFromLocked(10)
			if roomID < 0 {
				ch.Mu.Unlock()
				break
			}
			modeRoll := (roomID + s.rng.Intn(20)) % 20
			if botRooms == 0 {
				modeRoll = 10
			} else if botRooms == 1 && wantRooms >= 2 {
				modeRoll = 0
			}
			roomType := RoomCondDeathMatch
			mp := proDeathmatchMaps[s.rng.Intn(len(proDeathmatchMaps))]
			title := proDmRoomTitles[s.rng.Intn(len(proDmRoomTitles))]
			killTime := (4 << 4) | 3 // 7 min / 60 kills
			maxSlots := 16
			if modeRoll < 6 {
				roomType = RoomCondBomb
				mp = proBombMaps[s.rng.Intn(len(proBombMaps))]
				title = proBombRoomTitles[s.rng.Intn(len(proBombRoomTitles))]
				killTime = (1 << 4) | 1 // 3 min / 5 rounds
				if roomID%2 == 0 {
					maxSlots = 10
				}
			} else if modeRoll < 9 {
				roomType = RoomCondAnnihilation
				killTime = (1 << 4) | 1
			}

			rm := NewRoomModel(roomID, ch, s.mgr, s.mgr)
			rm.Name = title
			rm.MapID = mp.MapID
			rm.MapName = mp.Name
			rm.Rule = 0
			rm.Stage = 0 // Normal PvP room (NOT Challenge / AI Match)
			rm.RoomType = roomType
			rm.GenerateSeed()
			rm.State = RoomStateREADY
			rm.LeaderName = leader.Nickname
			rm.Ping = 5
			rm.Limit = 0 // Entry during match allowed so humans can join anytime
			rm.WeaponsFlag = 0x1ff
			rm.BalanceType = 1
			rm.KillTime = killTime
			rm.AILevel = 8 + s.rng.Intn(2) // Level 8..9 hint for 3D bots when human joins
			rm.SetSlotCount(maxSlots, true, false)
			rm.CountPlayers = maxSlots
			rm.CountMaxSlots = maxSlots
			ch.AddRoomLocked(rm)
			ch.Mu.Unlock()

			rm.Mu.Lock()
			if slot := rm.AddPlayer(leader, TeamFR); slot >= 0 {
				rm.Leader = slot
				rm.Slots[slot].State = SlotStateNORMAL
			}
			extra := 5 + s.rng.Intn(5) // total 6..10 bots across Red & Blue
			if extra > maxSlots-3 {
				extra = maxSlots - 3
			}
			for j := 0; j < extra && len(idle) > 0; j++ {
				bot := idle[len(idle)-1]
				idle = idle[:len(idle)-1]
				joinTeam := TeamCT
				if j%2 == 1 {
					joinTeam = TeamFR
				}
				if slot := rm.AddPlayer(bot, joinTeam); slot >= 0 {
					rm.Slots[slot].State = SlotStateREADY
				}
			}
			s.rooms[rm.UniqueRoomID] = &botRoomMeta{chKey: key, startedAt: now}
			rm.Mu.Unlock()
			botRooms++
		}
	}
}

func (m *Manager) BotSimCount() int {
	m.mu.RLock()
	sim := m.botSim
	m.mu.RUnlock()
	if sim == nil {
		return 0
	}
	sim.mu.Lock()
	n := len(sim.bots)
	sim.mu.Unlock()
	return n
}

func (m *Manager) SimStats() SimStatsInfo {
	var mem runtime.MemStats
	runtime.ReadMemStats(&mem)

	m.mu.RLock()
	realCnt := len(m.clients)
	sim := m.botSim
	var chs []*ChannelModel
	for _, sid := range []int{1, 2, 3} {
		chs = append(chs, m.channels[sid]...)
	}
	m.mu.RUnlock()

	botCnt := 0
	if sim != nil {
		sim.mu.Lock()
		botCnt = len(sim.bots)
		sim.mu.Unlock()
	}

	activeRooms, battleRooms, waitingRooms := 0, 0, 0
	chStats := make([]SimChannelStat, 0, len(chs))
	for _, ch := range chs {
		if ch == nil {
			continue
		}
		rms := ch.RoomsSnapshot()
		lb := ch.LobbySnapshot()
		pLen := ch.PlayersLen()
		for _, rm := range rms {
			if rm == nil {
				continue
			}
			rm.Mu.Lock()
			if !rm.Destroyed && rm.GetCountPlayers() > 0 {
				activeRooms++
				if rm.State == RoomStateBATTLE {
					battleRooms++
				} else {
					waitingRooms++
				}
			}
			rm.Mu.Unlock()
		}
		if pLen > 0 || len(rms) > 0 {
			chStats = append(chStats, SimChannelStat{
				ServerID: ch.ServerID,
				Channel:  ch.ID,
				Players:  pLen,
				Lobby:    len(lb),
				Rooms:    len(rms),
			})
		}
	}

	return SimStatsInfo{
		Enabled:      sim != nil && botCnt > 0,
		BotPlayers:   botCnt,
		RealPlayers:  realCnt,
		TotalOnline:  realCnt + botCnt,
		ActiveRooms:  activeRooms,
		BattleRooms:  battleRooms,
		WaitingRooms: waitingRooms,
		Goroutines:   runtime.NumGoroutine(),
		NumCPU:       runtime.NumCPU(),
		HeapAllocMB:  float64(mem.HeapAlloc) / (1024 * 1024),
		SysMemMB:     float64(mem.Sys) / (1024 * 1024),
		NumGC:        mem.NumGC,
		Channels:     chStats,
	}
}
