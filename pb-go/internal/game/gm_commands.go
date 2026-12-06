package game

import (
	"context"
	"fmt"
	"strconv"
	"strings"
	"sync"
	"time"
	"unicode"

	"pb-go/internal/auth"
	"pb-go/internal/proto/pb"
	"pb-go/internal/shared"
)

type gmCommand struct {
	name       string
	desc       string
	permission string
	args       string
	exec       func(c *GameClient, args []string, quoted []bool) (string, error)
}

var (
	gmPermsMu sync.RWMutex
	gmPerms   = map[int]map[string]bool{}

	gmSysMu  sync.Mutex
	gmSysCfg = struct {
		udpType   int
		debug     bool
		test      bool
		debugPing bool
	}{udpType: 3}
)

var gmUDPNames = []string{"NONE", "RELAY", "RELAY_P2P", "RELAY", "CLIENT"}

var gmPlayTime = map[int]int{5: 85, 10: 101, 15: 117, 20: 133, 25: 149, 30: 165}

var gmWeaponsFlag = map[string]struct {
	flag int
	msg  string
}{
	"all": {511, "All Weapons (AR, SMG, SR, SG, MG, SHD)"},
	"ar":  {31, "Weapon Assault Rifle (Only)"},
	"smg": {47, "Weapon Sub Machine Gun (Only)"},
	"sr":  {79, "Weapon Sniper Rifle (Only)"},
	"sg":  {143, "Weapon Shot Gun (Only)"},
	"mg":  {271, "Weapon Machine Gun (Only)"},
	"rpg": {511, "Weapon RPG-7 (Only) - Hot Glitch"},
}

var gmHelpDetail = map[string][]string{
	"help":        {":help [page] - list the commands you may run (5 per page)", ":help <command> - syntax and examples of one command"},
	"endbattle":   {":endbattle - ends the running battle of your room (you must be inside a started match)"},
	"host":        {":host wpn <all|ar|smg|sr|sg|mg|rpg> - restrict the room weapons (room leader, in a room)", ":host time <minutes> - room play time (3, 5, 7, 10, 15, 20, 25, 30)", ":host compe <on|off> - competitive mode (room must have 3v3, 4v4 or 5v5 slots)", "e.g. :host wpn sr"},
	"sendmsg":     {":sendmsg room <text> - message to everyone in your room", ":sendmsg channel <text> - message to the lobby of your channel", ":sendmsg player <text> - message to every online player", "e.g. :sendmsg player Server restart in 5 minutes"},
	"roominfo":    {":roominfo time <n> - room time (before the match starts)", ":roominfo flags <n> - weapons flag (number)", ":roominfo killcam <0-255> - kill cam value"},
	"sys":         {":sys udp <1-4> - UDP mode", ":sys debug <0|1> | :sys test <0|1> | :sys ping <0|1> - debug / test / ping modes", ":sys reload <pase|classic_mode> - reload battle pass / classic mode", ":sys title all - unlock every title for yourself"},
	"teamcash":    {":teamcash <red|blue> <cash> - gives cash to every player of a team in your room", "e.g. :teamcash red 1000"},
	"title":       {":title - unlock every title for yourself"},
	"reports":     {":reports - latest player reports", ":reports <nick> - reports of / against one nick (\"quotes\" for spaces)"},
	"mute":        {":mute <nick> <minutes> - silence a player in chat (1-43200); 0 lifts it", "e.g. :mute teste3 30"},
	"bugs":        {":bugs [n] - latest bug reports (n 1-20, default 5)"},
	"refreshshop": {":refreshshop - reload the shop catalog and resend it to you"},
	"player": {
		":player gift <gold|cash|tags> <amount> <uid|nick> - give currency (e.g. :player gift gold 5000 teste3)",
		":player gift item <goodsId> <uid|nick> - give an item",
		":player kick <nick|uid> [seconds] - disconnect an online player (e.g. :player kick teste3)",
		":player ban normal <days> <uid|nick> - ban for N days",
		":player ban permanent <days> <uid|nick> - permanent ban (days is ignored, any number)",
		":player title <nick|uid> - unlock every title of another player (online or offline; e.g. :player title teste3)",
		":player xtx ci <goodsId|itemId> - give yourself an item; :player xtx cia <id> <uid|nick> - give one to another player",
	},
}

func (m *Manager) LoadPermissions(ctx context.Context) {
	if m == nil || m.DB == nil || m.DB.Pool == nil {
		return
	}
	pRows, err := shared.QueryMaps(ctx, m.DB.Pool, `SELECT key, name FROM system_permissions ORDER BY key ASC`)
	if err != nil {
		return
	}
	names := make(map[int]string, len(pRows))
	for _, x := range pRows {
		names[shared.AsInt(x["key"])] = shared.AsStr(x["name"])
	}
	next := make(map[int]map[string]bool)
	lRows, _ := shared.QueryMaps(ctx, m.DB.Pool, `SELECT key FROM system_access_levels ORDER BY key ASC`)
	for _, x := range lRows {
		next[shared.AsInt(x["key"])] = make(map[string]bool)
	}
	rRows, _ := shared.QueryMaps(ctx, m.DB.Pool, `SELECT level_key, permission_key FROM system_access_rights ORDER BY level_key ASC, permission_key ASC`)
	for _, x := range rRows {
		lv := shared.AsInt(x["level_key"])
		if next[lv] == nil {
			next[lv] = make(map[string]bool)
		}
		if nm := names[shared.AsInt(x["permission_key"])]; nm != "" {
			next[lv][nm] = true
		}
	}
	gmPermsMu.Lock()
	gmPerms = next
	gmPermsMu.Unlock()
}

func gmHasPermission(p *shared.Account, perm string) bool {
	if p == nil {
		return false
	}
	gmPermsMu.RLock()
	hasTable := len(gmPerms) > 0
	ok := gmPerms[p.Access][perm]
	gmPermsMu.RUnlock()
	if hasTable {
		if ok {
			return true
		}
		// Fallback if rank-based GM without DB row
		if p.Access == 0 && p.IsGM() {
			return perm != "developercommand"
		}
		return false
	}
	if !p.IsGM() {
		return false
	}
	if perm == "developercommand" {
		return p.AuthLevel() >= shared.AccessGameMaster
	}
	return true
}

func gmTokenize(rest string) (args []string, quoted []bool) {
	i := 0
	n := len(rest)
	for i < n {
		for i < n && (rest[i] == ' ' || rest[i] == '\t') {
			i++
		}
		if i >= n {
			break
		}
		if rest[i] == '"' {
			i++
			start := i
			for i < n && rest[i] != '"' {
				i++
			}
			args = append(args, rest[start:i])
			quoted = append(quoted, true)
			if i < n && rest[i] == '"' {
				i++
			}
		} else {
			start := i
			for i < n && rest[i] != ' ' && rest[i] != '\t' {
				i++
			}
			args = append(args, rest[start:i])
			quoted = append(quoted, false)
		}
	}
	return args, quoted
}

func gmTitleCase(s string) string {
	if s == "" {
		return s
	}
	parts := strings.SplitN(s, " ", 2)
	r := []rune(strings.ToLower(parts[0]))
	for i, ch := range r {
		if unicode.IsLetter(ch) {
			r[i] = unicode.ToUpper(ch)
			break
		}
	}
	if len(parts) == 2 {
		return string(r) + " " + parts[1]
	}
	return string(r)
}

func gmTryInt(s string) (int, bool) {
	t := strings.TrimSpace(s)
	if t == "" {
		return 0, false
	}
	v, err := strconv.ParseInt(t, 10, 32)
	if err != nil {
		return 0, false
	}
	return int(v), true
}

func gmTryInt64(s string) (int64, bool) {
	t := strings.TrimSpace(s)
	if t == "" {
		return 0, false
	}
	v, err := strconv.ParseInt(t, 10, 64)
	if err != nil {
		return 0, false
	}
	return v, true
}

func gmToChat(mgr *Manager, a *shared.Account, text string) {
	if a == nil {
		return
	}
	for _, line := range strings.Split(strings.ReplaceAll(text, "\r\n", "\n"), "\n") {
		line = strings.TrimSpace(line)
		if line == "" {
			continue
		}
		if len([]rune(line)) > 240 {
			line = string([]rune(line)[:240])
		}
		mgr.SendAccount(a, LobbyChatAck(0, "Server", 5, false, line))
	}
}

func gmToAllChat(mgr *Manager, text string) {
	mgr.mu.RLock()
	cls := make([]*GameClient, 0, len(mgr.clients))
	for _, cl := range mgr.clients {
		cls = append(cls, cl)
	}
	mgr.mu.RUnlock()
	for _, cl := range cls {
		if cl != nil && cl.Player != nil {
			gmToChat(mgr, cl.Player, text)
		}
	}
}

func gmLookupAccount(c *GameClient, uid *int64, nick string) *shared.Account {
	if uid != nil {
		if a := c.Mgr.GetAccount(*uid); a != nil && !a.IsBotSim {
			return a
		}
		if c.Mgr.DB != nil && c.Mgr.DB.Pool != nil {
			if a, err := shared.GetAccountDB(c.Ctx(), c.Mgr.DB.Pool, "player_id", *uid, 31, false, c.Mgr.Cfg.Now()); err == nil {
				return a
			}
		}
		return nil
	}
	_, a, ok := c.Mgr.findRealAccountByNick(c.Ctx(), nick)
	if ok {
		return a
	}
	return nil
}

func (c *GameClient) gmUnlockAllTitles(t *shared.Account) int {
	if t == nil || t.Title == nil {
		return 0
	}
	t.Mu.Lock()
	n := 0
	for id := 1; id <= 44; id++ {
		if def, ok := lookupTitleDef(id); ok && (t.Title.Flags&(uint64(1)<<uint(id))) == 0 {
			n++
			t.Title.Flags |= uint64(1) << uint(id)
			if def.Slot > t.Title.Slots {
				t.Title.Slots = def.Slot
			}
		}
	}
	slots := t.Title.Slots
	flags := t.Title.Flags
	granted := c.Mgr.EnsureOwnedTitleAwardsLocked(c.Ctx(), t, c.Mgr.Cfg.Now())
	var invPkt []byte
	if len(granted) > 0 {
		invPkt = InventoryGetInfoAck(0, t, granted)
	}
	pkt := TitleInfoAck(t)
	t.Mu.Unlock()
	if len(invPkt) > 0 {
		c.Mgr.SendAccount(t, invPkt)
	}
	if n > 0 {
		if c.Mgr.DB != nil && c.Mgr.DB.Pool != nil {
			shared.Update1(c.Ctx(), c.Mgr.DB.Pool, "player_titles", "slots", slots, "owner_id", t.PlayerID)
			shared.Update1(c.Ctx(), c.Mgr.DB.Pool, "player_titles", "flags", strconv.FormatUint(flags, 10), "owner_id", t.PlayerID)
		}
		c.Mgr.SendAccount(t, pkt)
	}
	return n
}

func gmRewardPopupAck(target *shared.Account, item *shared.ItemsModel) []byte {
	cnt := 0
	if target != nil && target.Inventory != nil {
		cnt = len(target.Inventory.Items)
	}
	return pb.NewWriter(16).WriteH(2430).WriteH(0).WriteH(uint16(cnt)).WriteC(1).WriteD(uint32(item.ID)).Bytes()
}

func (c *GameClient) gmGrantWithPopup(target *shared.Account, item *shared.ItemsModel) {
	if target == nil || item == nil {
		return
	}
	c.Mgr.SendAccount(target, gmRewardPopupAck(target, item))
	now := c.Mgr.Cfg.Now()
	var pool = c.Mgr.dbPool()
	target.Mu.Lock()
	var pkt []byte
	if item.ID/100000 == 6 && target.Character != nil && target.Character.GetCharacter(item.ID) == nil {
		if ch := createCharacterWithPool(c.Ctx(), pool, now, target, item, item.Name); ch != nil {
			pkt = CreateCharaAck(0, 3, ch, target)
		}
	} else if createItemModel(c.Ctx(), pool, c.Mgr.Shop, now, item, target) {
		pkt = InventoryGetInfoAck(0, target, []*shared.ItemsModel{item})
	}
	target.Mu.Unlock()
	if len(pkt) > 0 {
		c.Mgr.SendAccount(target, pkt)
	}
}

func (c *GameClient) gmResolveItem(val int) *shared.ItemsModel {
	if c.Mgr.Shop != nil {
		if g := c.Mgr.Shop.GetGood(val); g != nil && g.Item != nil {
			return g.Item.Clone()
		}
		if g := c.Mgr.Shop.GetGoodByItemID(val); g != nil && g.Item != nil {
			return g.Item.Clone()
		}
	}
	if val < 100000 {
		return nil
	}
	eq := shared.ItemEquipPermanent
	if shared.GetItemCategory(val) == shared.ItemCatCoupon {
		eq = shared.ItemEquipDurable
	}
	return shared.NewItemsModel(val, "Command Item", eq, 1)
}

func (c *GameClient) gmSaveBan(t *shared.Account, days int) (int64, bool) {
	if c.Mgr.DB == nil || c.Mgr.DB.Pool == nil || t == nil {
		return 0, false
	}
	var oid int64
	now := time.Now()
	err := c.Mgr.DB.Pool.QueryRow(c.Ctx(),
		`INSERT INTO base_ban_history(owner_id, player_id, type, value, reason, start_date, expire_date) VALUES($1, $1, 'ACCOUNT', $2, 'GM Command', $3, $4) RETURNING object_id`,
		strconv.FormatInt(t.PlayerID, 10), strconv.FormatInt(t.PlayerID, 10), now, now.Add(time.Duration(days)*24*time.Hour)).Scan(&oid)
	if err != nil {
		return 0, false
	}
	return oid, true
}

func gmBuildCommands() []gmCommand {
	return []gmCommand{
		{
			name: "endbattle", desc: "End work in progress battle", permission: "moderatorcommand", args: "",
			exec: func(c *GameClient, _ []string, _ []bool) (string, error) {
				rm := roomOf(c.Player)
				if rm == nil {
					return "A room is required to execute the command.", nil
				}
				rm.Mu.Lock()
				st := rm.State
				var slotSt int
				if s := rm.GetSlot(c.Player.SlotID); s != nil {
					slotSt = s.State
				}
				rm.Mu.Unlock()
				if st < RoomStateLOADING || slotSt < SlotStateREADY {
					return "Oops! the battle hasn't started.", nil
				}
				EndBattleForced(c.Mgr, rm)
				return "Battle ended.", nil
			},
		},
		{
			name: "help", desc: "Show available commands", permission: "helpcommand", args: "%page% (optional)",
			exec: func(c *GameClient, a []string, _ []bool) (string, error) {
				cmds := gmBuildCommands()
				var mine []gmCommand
				for _, cmd := range cmds {
					if gmHasPermission(c.Player, cmd.permission) {
						mine = append(mine, cmd)
					}
				}
				if len(a) != 0 {
					if _, isNum := gmTryInt(a[0]); !isNum {
						nm := strings.TrimPrefix(strings.ToLower(a[0]), ":")
						for _, cmd := range mine {
							if cmd.name == nm {
								gmToChat(c.Mgr, c.Player, fmt.Sprintf(":%s - %s", cmd.name, cmd.desc))
								if det, ok := gmHelpDetail[cmd.name]; ok {
									for _, l := range det {
										gmToChat(c.Mgr, c.Player, l)
									}
								} else {
									gmToChat(c.Mgr, c.Player, fmt.Sprintf(":%s %s", cmd.name, cmd.args))
								}
								return fmt.Sprintf("Help of '%s' displayed", cmd.name), nil
							}
						}
						return fmt.Sprintf("Command '%s' not found. Use :help to list the commands.", nm), nil
					}
				}
				page := 1
				if len(a) != 0 {
					if n, ok := gmTryInt(a[0]); ok && n > 0 {
						page = n
					}
				}
				pages := (len(mine) + 4) / 5
				if pages < 1 {
					pages = 1
				}
				if page < 1 || page > pages {
					return fmt.Sprintf("Please insert a valid page. Pages: %d", pages), nil
				}
				start := (page - 1) * 5
				end := start + 5
				if end > len(mine) {
					end = len(mine)
				}
				gmToChat(c.Mgr, c.Player, fmt.Sprintf("Commands (%d/%d) - \":help <command>\" shows syntax and examples:", page, pages))
				for _, cmd := range mine[start:end] {
					gmToChat(c.Mgr, c.Player, fmt.Sprintf(":%s %s -> %s", cmd.name, cmd.args, cmd.desc))
				}
				if page == pages {
					gmToChat(c.Mgr, c.Player, "Comandos de jogador (todos): /ajuda /ping /bug /denunciar /w /r /votekick /votelider /sim /nao")
				}
				return fmt.Sprintf("Displayed commands page '%d' of '%d'", page, pages), nil
			},
		},
		{
			name: "host", desc: "Change room options (AI Only)", permission: "hostcommand", args: "%options% %value%",
			exec: func(c *GameClient, a []string, _ []bool) (string, error) {
				rm := roomOf(c.Player)
				if rm == nil {
					return "A room is required to execute the command.", nil
				}
				if len(a) == 0 {
					return "Usage: :host <wpn|time|compe> <value>", nil
				}
				opt := strings.ToLower(a[0])
				if len(a) == 1 {
					// Legacy slot/nick handoff support
					slotIdx := -1
					if n, ok := gmTryInt(a[0]); ok && n >= 0 && n < 18 {
						slotIdx = n
					} else if target := ResolveRoomNick(rm, a[0]); target != nil {
						slotIdx = target.SlotID
					}
					if slotIdx >= 0 {
						rm.Mu.Lock()
						if rm.State >= RoomStateLOADING {
							handoffLeaderLocked(c.Mgr, rm, slotIdx)
						} else {
							rm.SetNewLeader(slotIdx, SlotStateEMPTY, -1, false)
							rm.SendToPlayers(ErrAck(3616, uint32(slotIdx)), rm.GetAllPlayers(-1, -1))
							rm.UpdateSlotsInfo()
						}
						rm.Mu.Unlock()
						return fmt.Sprintf("Host changed to slot %d.", slotIdx), nil
					}
				}
				rm.Mu.Lock()
				leader := rm.Leader
				leaderSlot := rm.GetSlot(leader)
				isLeader := leader == c.Player.SlotID && leaderSlot != nil && leaderSlot.PlayerID == c.Player.PlayerID
				rm.Mu.Unlock()
				if !isLeader {
					return "This Command Is Only Valid For Host (Room Leader).", nil
				}
				if len(a) < 2 {
					return fmt.Sprintf("Command %s missing value.", gmTitleCase(opt)), nil
				}
				val := strings.ToLower(a[1])
				switch opt {
				case "wpn":
					w, ok := gmWeaponsFlag[val]
					if !ok {
						w = gmWeaponsFlag["all"]
						w.msg = "Weapon Default (Value Not Founded)"
					}
					rm.Mu.Lock()
					rm.WeaponsFlag = w.flag
					rm.UpdateRoomInfo()
					rm.Mu.Unlock()
					return w.msg, nil
				case "time":
					m, ok := gmTryInt(val)
					if !ok {
						return "", fmt.Errorf("FormatException: %s", val)
					}
					if kt, exists := gmPlayTime[m]; exists {
						rm.Mu.Lock()
						rm.KillTime = kt
						rm.UpdateRoomInfo()
						rm.Mu.Unlock()
						return fmt.Sprintf("%s %d Minutes", gmTitleCase(opt), m), nil
					}
					return fmt.Sprintf("%s None! (Wrong Value)", gmTitleCase(opt)), nil
				case "compe":
					switch val {
					case "on":
						rm.Mu.Lock()
						n := rm.GetSlotCount()
						if n != 6 && n != 8 && n != 10 {
							rm.Mu.Unlock()
							return "Please change the slots to (3v3) or (4v4) or (5v5)", nil
						}
						rm.Name = "Competitive!!!"
						rm.Competitive = true
						rm.UpdateRoomInfo()
						rm.Mu.Unlock()
						return fmt.Sprintf("%stitive Enabled!", gmTitleCase(opt)), nil
					case "off":
						rm.Mu.Lock()
						rm.Name = "Feel the Headshots!!"
						rm.Competitive = false
						rm.UpdateRoomInfo()
						rm.Mu.Unlock()
						return fmt.Sprintf("%stitive Disabled!", gmTitleCase(opt)), nil
					default:
						return fmt.Sprintf("Unable to use Competitive command! (Wrong Value: %s)", val), nil
					}
				default:
					return fmt.Sprintf("Command %s was not founded!", gmTitleCase(opt)), nil
				}
			},
		},
		{
			name: "sendmsg", desc: "Send messages", permission: "moderatorcommand", args: "%options% %text%",
			exec: func(c *GameClient, a []string, _ []bool) (string, error) {
				if len(a) < 2 {
					return "Usage: :sendmsg <room|channel|player> <text>", nil
				}
				opt := strings.ToLower(a[0])
				text := strings.Join(a[1:], " ")
				switch opt {
				case "room":
					rm := roomOf(c.Player)
					if rm == nil {
						return "A room is required to execute the command.", nil
					}
					rm.Mu.Lock()
					players := rm.GetAllPlayers(-1, -1)
					rm.Mu.Unlock()
					for _, x := range players {
						gmToChat(c.Mgr, x, text)
					}
					return fmt.Sprintf("Message sended to current Room Id: %d", rm.RoomID+1), nil
				case "channel":
					ch := c.Mgr.GetChannel(c.Player.ServerID, c.Player.ChannelID)
					if ch == nil {
						return "Please run the command in the lobby.", nil
					}
					for _, x := range ch.LobbySnapshot() {
						gmToChat(c.Mgr, x, text)
					}
					return fmt.Sprintf("Message sended to current Channel Id: %d", ch.ID+1), nil
				case "player":
					gmToAllChat(c.Mgr, text)
					online, _ := c.Mgr.StatsSnapshot()
					return fmt.Sprintf("Message sended to %d total of player(s)", online), nil
				default:
					return fmt.Sprintf("Command %s was not founded!", gmTitleCase(opt)), nil
				}
			},
		},
		{
			name: "roominfo", desc: "Change room options", permission: "moderatorcommand", args: "%options% %value%",
			exec: func(c *GameClient, a []string, _ []bool) (string, error) {
				rm := roomOf(c.Player)
				if rm == nil {
					return "A room is required to execute the command.", nil
				}
				if len(a) == 0 {
					rm.Mu.Lock()
					info := fmt.Sprintf("Room #%d '%s' | State=%d Map=%d Leader=%d Players=%d", rm.RoomID+1, rm.Name, rm.State, rm.MapID, rm.Leader, rm.GetCountPlayers())
					rm.Mu.Unlock()
					return info, nil
				}
				if len(a) < 2 {
					return "Usage: :roominfo <time|flags|killcam> <value>", nil
				}
				opt := strings.ToLower(a[0])
				val, ok := gmTryInt(a[1])
				if !ok {
					return "", fmt.Errorf("FormatException: %s", a[1])
				}
				switch opt {
				case "time":
					n := val * 6
					if n < 0 {
						return fmt.Sprintf("Oops! Map 'index' Isn't Supposed To Be: %s. Try an Higher Value.", a[1]), nil
					}
					rm.Mu.Lock()
					var slotSt int
					if s := rm.GetSlot(c.Player.SlotID); s != nil {
						slotSt = s.State
					}
					if rm.State >= RoomStateLOADING || slotSt >= SlotStateREADY {
						rm.Mu.Unlock()
						return "Oops! You Can't Change The 'time' While The Room Has Started Game Match.", nil
					}
					rm.KillTime = n
					rm.UpdateRoomInfo()
					rm.Mu.Unlock()
					times := []int{3, 3, 3, 5, 7, 5, 10, 15, 20, 25, 30}
					idx := n >> 4
					mins := 5
					if idx >= 0 && idx < len(times) {
						mins = times[idx] % 60
					}
					return fmt.Sprintf("%s Changed To %d Minutes", gmTitleCase(opt), mins), nil
				case "flags":
					rm.Mu.Lock()
					rm.WeaponsFlag = val
					rm.UpdateRoomInfo()
					rm.Mu.Unlock()
					return fmt.Sprintf("%s Changed To %d", gmTitleCase(opt), val), nil
				case "killcam":
					if val < 0 || val > 255 {
						return "", fmt.Errorf("OverflowException")
					}
					rm.Mu.Lock()
					rm.KillCam = val
					rm.UpdateRoomInfo()
					rm.Mu.Unlock()
					return fmt.Sprintf("%s Changed To %d", gmTitleCase(opt), val), nil
				default:
					return fmt.Sprintf("Command %s was not founded!", gmTitleCase(opt)), nil
				}
			},
		},
		{
			name: "sys", desc: "change server settings", permission: "developercommand", args: "%options% %value%",
			exec: func(c *GameClient, a []string, _ []bool) (string, error) {
				if len(a) == 0 {
					online, rooms := c.Mgr.StatsSnapshot()
					return fmt.Sprintf("PB-Go Server | Online=%d Salas=%d", online, rooms), nil
				}
				if len(a) < 2 {
					return "Usage: :sys <udp|debug|test|ping|reload|title> <value>", nil
				}
				opt := strings.ToLower(a[0])
				val := strings.ToLower(a[1])
				switch opt {
				case "udp":
					n, ok := gmTryInt(val)
					if !ok {
						return "", fmt.Errorf("FormatException: %s", val)
					}
					gmSysMu.Lock()
					cur := gmSysCfg.udpType
					if n != cur && n >= 1 && n <= 4 {
						gmSysCfg.udpType = n
					}
					gmSysMu.Unlock()
					if n == cur {
						return fmt.Sprintf("UDP State Already Changed To: %d", cur), nil
					}
					if n < 1 || n > 4 {
						return fmt.Sprintf("Cannot Change UDP State To: %d", n), nil
					}
					return fmt.Sprintf("%s State Changed (%d - %s)", gmTitleCase(opt), n, gmUDPNames[n]), nil
				case "debug", "test", "ping":
					n, ok := gmTryInt(val)
					if !ok {
						return "", fmt.Errorf("FormatException: %s", val)
					}
					on := n == 1
					gmSysMu.Lock()
					var prev bool
					switch opt {
					case "debug":
						prev = gmSysCfg.debug
						gmSysCfg.debug = on
					case "test":
						prev = gmSysCfg.test
						gmSysCfg.test = on
					default:
						prev = gmSysCfg.debugPing
						gmSysCfg.debugPing = on
					}
					gmSysMu.Unlock()
					label := gmTitleCase(opt)
					if on == prev {
						return fmt.Sprintf("%s Mode Already Changed To: %t", label, on), nil
					}
					state := "Disabled"
					if on {
						state = "Enabled"
					}
					return fmt.Sprintf("%s Mode '%s'", gmTitleCase(opt), state), nil
				case "reload":
					if val == "pase" {
						if c.Mgr.Data != nil && c.Mgr.DB != nil && c.Mgr.DB.Pool != nil {
							_ = c.Mgr.Data.LoadBattlePass(c.Ctx(), c.Mgr.DB.Pool, c.Mgr.Cfg.Now())
						}
						c.sendPacket(auth.SeasonChallengeInfoAck(c.Mgr.Data, c.Player))
						return "Refresh CHALLENGE_INFO_ACK!", nil
					}
					if val == "classic_mode" {
						return "Refresh Classic Mode Manager!", nil
					}
					return fmt.Sprintf("%s Opción de 'reload' no válida: %s. Use 'pase' o 'classic_mode'.", gmTitleCase(opt), val), nil
				case "title":
					if val != "all" {
						return fmt.Sprintf("%s Arguments was not valid!", gmTitleCase(opt)), nil
					}
					c.gmUnlockAllTitles(c.Player)
					return fmt.Sprintf("%s Successfully Opened!", gmTitleCase(opt)), nil
				default:
					return fmt.Sprintf("Command %s was not founded!", gmTitleCase(opt)), nil
				}
			},
		},
		{
			name: "teamcash", desc: "Send cash to a team", permission: "gamemastercommand", args: "%team% %cash% (Team = red/blue)",
			exec: func(c *GameClient, a []string, _ []bool) (string, error) {
				rm := roomOf(c.Player)
				if rm == nil {
					return "Please execute the command in a room", nil
				}
				if len(a) != 2 {
					return "Please use correct command usage, :teamcash %team% %cash%", nil
				}
				v, ok := gmTryInt(a[1])
				if !ok {
					return "Please use correct number as value", nil
				}
				teamStr := strings.ToLower(a[0])
				if teamStr != "red" && teamStr != "blue" {
					return "Please use correct team, 'red' or 'blue'", nil
				}
				tIdx := 0
				if teamStr == "blue" {
					tIdx = 1
				}
				rm.Mu.Lock()
				var targets []*shared.Account
				for i := 0; i < 18; i++ {
					if i%2 == tIdx && rm.Slots[i].PlayerID > 0 {
						if x := c.Mgr.GetAccount(rm.Slots[i].PlayerID); x != nil && !x.IsBotSim {
							targets = append(targets, x)
						}
					}
				}
				rm.Mu.Unlock()
				for _, x := range targets {
					x.Mu.Lock()
					if shared.AddMoney(c.Ctx(), c.Mgr.dbPool(), x, 0, v, x.Tags) {
						pt := auth.PointCashAck(0, x.Cash, x.Gold, x.Tags)
						x.Mu.Unlock()
						c.Mgr.SendAccount(x, pt)
					} else {
						x.Mu.Unlock()
					}
				}
				return fmt.Sprintf("'%d' cash sended to team %s", v, teamStr), nil
			},
		},
		{
			name: "title", desc: "Unlock all title", permission: "gamemastercommand", args: "",
			exec: func(c *GameClient, _ []string, _ []bool) (string, error) {
				c.gmUnlockAllTitles(c.Player)
				return "All title Successfully Opened!", nil
			},
		},
		{
			name: "reports", desc: "List player reports (of or against a nick)", permission: "moderatorcommand", args: "%nick% (optional, \"quotes\" for spaces)",
			exec: func(c *GameClient, a []string, _ []bool) (string, error) {
				args, _ := gmTokenize(strings.Join(a, " "))
				nick := ""
				if len(args) > 0 {
					nick = args[0]
				}
				for _, l := range ReportsSummary(c.Ctx(), c.Mgr, nick, 10) {
					gmToChat(c.Mgr, c.Player, l)
				}
				if nick != "" {
					return fmt.Sprintf("Reports of '%s' displayed", nick), nil
				}
				return "Latest reports displayed", nil
			},
		},
		{
			name: "mute", desc: "Mute a player in chat (0 minutes = lift)", permission: "moderatorcommand", args: "%nick% %minutes%",
			exec: func(c *GameClient, a []string, _ []bool) (string, error) {
				tk, _ := gmTokenize(strings.Join(a, " "))
				if len(tk) < 2 {
					return "Please use correct command usage, :mute %nick% %minutes% (0 to 43200)", nil
				}
				mins, ok := gmTryInt(tk[len(tk)-1])
				if !ok || mins < 0 || mins > 43200 {
					return "Please use correct command usage, :mute %nick% %minutes% (0 to 43200)", nil
				}
				nick := strings.Join(tk[:len(tk)-1], " ")
				t := gmLookupAccount(c, nil, nick)
				if t == nil {
					return fmt.Sprintf("Player with Nickname: %s doesn't Exist!", nick), nil
				}
				if t.PlayerID == c.Player.PlayerID {
					return "Can't mute yourself", nil
				}
				if t.Access > c.Player.Access {
					return "Can't mute Higher Access Level Than Yours", nil
				}
				ApplyMuteWithReason(c.Ctx(), c.Mgr, t, mins, fmt.Sprintf("GM :mute by %s", c.Player.Nickname), c.Mgr.Cfg.Now().UnixMilli())
				if mins == 0 {
					gmToChat(c.Mgr, t, "Você pode falar no chat novamente.")
					return fmt.Sprintf("Player '%s' has been un-muted", t.Nickname), nil
				}
				gmToChat(c.Mgr, t, fmt.Sprintf("Você foi silenciado por %d minutos por um moderador.", mins))
				gmToAllChat(c.Mgr, fmt.Sprintf("Player '%s' has been muted for %d Minutes!", t.Nickname, mins))
				return fmt.Sprintf("Player '%s' muted for %d Minutes", t.Nickname, mins), nil
			},
		},
		{
			name: "bugs", desc: "List the latest bug reports", permission: "moderatorcommand", args: "%n% (optional, default 5)",
			exec: func(c *GameClient, a []string, _ []bool) (string, error) {
				n := 5
				if len(a) > 0 {
					if parsed, ok := gmTryInt(a[0]); ok {
						n = parsed
					}
				}
				if n < 1 {
					n = 1
				} else if n > 20 {
					n = 20
				}
				for _, l := range BugsSummary(c.Ctx(), c.Mgr, n) {
					gmToChat(c.Mgr, c.Player, l)
				}
				return fmt.Sprintf("Latest %d bug reports displayed", n), nil
			},
		},
		{
			name: "refreshshop", desc: "Reload the shop catalog", permission: "gamemastercommand", args: "",
			exec: func(c *GameClient, _ []string, _ []bool) (string, error) {
				if c.Mgr.Shop != nil && c.Mgr.DB != nil && c.Mgr.DB.Pool != nil {
					c.Mgr.Shop.LoadShop(c.Ctx(), c.Mgr.DB.Pool, c.Mgr.Cfg.Now())
				}
				for _, b := range FullCatalog(c.Mgr.Shop, c.Player, true) {
					c.sendPacket(b)
				}
				c.sendPacket(SaillistAck(true, c.Mgr.Cfg.Now()))
				return "Success Refresh shop", nil
			},
		},
		{
			name: "player", desc: "modify value of player", permission: "gamemastercommand", args: "%options1% %options2% %value% %uid%",
			exec: func(c *GameClient, a []string, quoted []bool) (string, error) {
				return c.gmExecutePlayer(a, quoted)
			},
		},
	}
}

func (c *GameClient) gmExecutePlayer(a []string, quoted []bool) (string, error) {
	qAt := func(i int) bool { return i < len(quoted) && quoted[i] }
	if len(a) >= 1 && strings.EqualFold(a[0], "title") {
		if len(a) < 2 || a[1] == "" {
			return "Usage: player title <nick|uid> (\"quotes\" for a nick with spaces or digits)", nil
		}
		var uidPtr *int64
		if !qAt(1) {
			if u, ok := gmTryInt64(a[1]); ok {
				uidPtr = &u
			}
		}
		label := "Nickname: " + a[1]
		if uidPtr != nil {
			label = fmt.Sprintf("UID: %d", *uidPtr)
		}
		t := gmLookupAccount(c, uidPtr, a[1])
		if t == nil {
			return fmt.Sprintf("Player with %s doesn't Exist!", label), nil
		}
		if t.PlayerID != c.Player.PlayerID && t.Access > c.Player.Access {
			return "Title failed! (Can't Change Higher Access Level Than Yours)", nil
		}
		n := c.gmUnlockAllTitles(t)
		online := c.Mgr.isRealOnline(t)
		if n > 0 && online {
			gmToChat(c.Mgr, t, fmt.Sprintf("Todos os títulos foram liberados por %s.", c.Player.Nickname))
		}
		suffix := ""
		if !online {
			suffix = " (offline, applies at next login)"
		}
		return fmt.Sprintf("Title All Titles Opened To UID: %d (%s) - %d new%s", t.PlayerID, t.Nickname, n, suffix), nil
	}
	if len(a) == 0 {
		return "Usage: player gift <gold|cash|tags|item> <value|goodsId> <uid|nick> | player kick <nick|uid> [seconds] | player ban <normal|permanent> <days> <uid|nick> | player title <nick|uid>", nil
	}
	o1 := strings.ToLower(a[0])
	o2 := ""
	if len(a) > 1 {
		o2 = strings.ToLower(a[1])
	}
	if o1 == "xtx" {
		switch o2 {
		case "ci":
			if len(a) < 3 {
				return "Usage: player xtx ci <GoodsId|ItemId>", nil
			}
			v, ok := gmTryInt(a[2])
			if !ok {
				return fmt.Sprintf("Invalid value: %s", a[2]), nil
			}
			it := c.gmResolveItem(v)
			if it == nil {
				return fmt.Sprintf("Goods/Item not found. '%d' is neither a valid GoodsId nor ItemId.", v), nil
			}
			c.gmGrantWithPopup(c.Player, it)
			return fmt.Sprintf("Xtx %s to self (%s)", it.Name, c.Player.Nickname), nil
		case "cia":
			if len(a) < 4 {
				return "Usage: player xtx cia <GoodsId|ItemId> <UID|Nick>", nil
			}
			v, ok := gmTryInt(a[2])
			if !ok {
				return fmt.Sprintf("Invalid value: %s", a[2]), nil
			}
			var uidPtr *int64
			if !qAt(3) {
				if u, uok := gmTryInt64(a[3]); uok {
					uidPtr = &u
				}
			}
			label := "Nickname: " + a[3]
			if uidPtr != nil {
				label = fmt.Sprintf("UID: %d", *uidPtr)
			}
			t := gmLookupAccount(c, uidPtr, a[3])
			if t == nil {
				return fmt.Sprintf("Player with %s doesn't Exist!", label), nil
			}
			if t.PlayerID == c.Player.PlayerID {
				return "Use 'ci' to give items to yourself.", nil
			}
			it := c.gmResolveItem(v)
			if it == nil {
				return fmt.Sprintf("Goods/Item not found. '%d' is neither a valid GoodsId nor ItemId.", v), nil
			}
			c.gmGrantWithPopup(t, it)
			return fmt.Sprintf("Xtx %s To UID: %d (%s)", it.Name, t.PlayerID, t.Nickname), nil
		default:
			return fmt.Sprintf("Command Xtx %s was not founded!", o2), nil
		}
	}
	if o1 == "kick" && (qAt(1) || (o2 != "uid" && o2 != "nick")) {
		if len(a) < 2 || a[1] == "" {
			return "Usage: player kick <nick|uid> [seconds]", nil
		}
		secStr := "0"
		if len(a) > 2 {
			secStr = a[2]
		}
		by := "nick"
		if !qAt(1) {
			if _, ok := gmTryInt64(a[1]); ok {
				by = "uid"
			}
		}
		targetArg := a[1]
		a = []string{"kick", by, secStr, targetArg}
		quoted = []bool{false, false, false, qAt(1)}
		o2 = by
	}
	const usage = "Usage: player gift <gold|cash|tags|item> <value|goodsId> <uid|nick> | player kick <nick|uid> <uid|nick> <seconds> | player ban <normal|permanent> <days> <uid|nick>"
	if len(a) < 4 {
		return usage, nil
	}
	val, ok := gmTryInt(a[2])
	if !ok {
		return usage, nil
	}
	var uidPtr *int64
	if !qAt(3) {
		if u, uok := gmTryInt64(a[3]); uok {
			uidPtr = &u
		}
	}
	who := "Nickname: " + a[3]
	if uidPtr != nil {
		who = fmt.Sprintf("UID: %d", *uidPtr)
	}
	switch o1 {
	case "gift":
		t := gmLookupAccount(c, uidPtr, a[3])
		if t == nil {
			return fmt.Sprintf("Player with %s doesn't Exist!", who), nil
		}
		switch o2 {
		case "gold", "cash", "tags":
			t.Mu.Lock()
			var okAdd bool
			switch o2 {
			case "gold":
				okAdd = shared.AddMoney(c.Ctx(), c.Mgr.dbPool(), t, val, 0, t.Tags)
			case "cash":
				okAdd = shared.AddMoney(c.Ctx(), c.Mgr.dbPool(), t, 0, val, t.Tags)
			case "tags":
				okAdd = shared.AddMoney(c.Ctx(), c.Mgr.dbPool(), t, 0, 0, t.Tags+val)
			}
			pkt := auth.PointCashAck(0, t.Cash, t.Gold, t.Tags)
			t.Mu.Unlock()
			if !okAdd {
				return fmt.Sprintf("%s Command wrong or not founded!", gmTitleCase(o1)), nil
			}
			c.Mgr.SendAccount(t, pkt)
			return fmt.Sprintf("%s %d Amount Of %s To UID: %d (%s)", gmTitleCase(o1), val, gmTitleCase(o2), t.PlayerID, t.Nickname), nil
		case "item":
			if c.Mgr.Shop == nil {
				return fmt.Sprintf("Goods Id: %d not founded!", val), nil
			}
			g := c.Mgr.Shop.GetGood(val)
			if g == nil || g.Item == nil {
				return fmt.Sprintf("Goods Id: %d not founded!", val), nil
			}
			it := g.Item.Clone()
			c.gmGrantWithPopup(t, it)
			return fmt.Sprintf("%s %s To UID: %d (%s)", gmTitleCase(o1), it.Name, t.PlayerID, t.Nickname), nil
		}
	case "kick":
		by := strings.ToLower(a[1])
		if by != "uid" && by != "nick" {
			break
		}
		var t *shared.Account
		if by == "uid" {
			if uidPtr != nil {
				t = c.Mgr.GetAccount(*uidPtr)
			}
		} else {
			t = c.Mgr.FindRealOnlineByNick(a[3])
		}
		if t == nil || !c.Mgr.isRealOnline(t) {
			return fmt.Sprintf("Player with %s doesn't Exist!", who), nil
		}
		if t.PlayerID == c.Player.PlayerID {
			return fmt.Sprintf("Player by %s failed! (Can't Kick Yourself)", who), nil
		}
		if t.Access > c.Player.Access {
			return fmt.Sprintf("Player by %s failed! (Can't Kick Higher Access Level Than Yours)", who), nil
		}
		c.Mgr.KickPlayer(t.PlayerID)
		return fmt.Sprintf("%s Player by %s Executed in %d Seconds!", gmTitleCase(o1), who, val), nil
	case "ban":
		if o2 != "normal" && o2 != "permanent" {
			break
		}
		t := gmLookupAccount(c, uidPtr, a[3])
		if t == nil {
			return fmt.Sprintf("Player with %s doesn't Exist!", who), nil
		}
		if t.PlayerID == c.Player.PlayerID {
			return fmt.Sprintf("Player by %s failed! (Can't Ban Yourself)", who), nil
		}
		if t.Access > c.Player.Access {
			return fmt.Sprintf("Player by %s failed! (Can't Ban Higher Access Level Than Yours)", who), nil
		}
		days := 999
		if o2 == "normal" {
			days = val
		}
		oid, saved := c.gmSaveBan(t, days)
		if !saved {
			return fmt.Sprintf("%s Command wrong or not founded!", gmTitleCase(o1)), nil
		}
		shared.Update1(c.Ctx(), c.Mgr.dbPool(), "accounts", "ban_object_id", oid, "player_id", t.PlayerID)
		if o2 == "normal" {
			gmToAllChat(c.Mgr, fmt.Sprintf("Player '%s' has been banned for %d Day(s)!", t.Nickname, days))
		} else {
			gmToAllChat(c.Mgr, fmt.Sprintf("Player '%s' has been permanently Banned!", t.Nickname))
		}
		t.BanObjectID = oid
		c.Mgr.KickPlayer(t.PlayerID)
		return fmt.Sprintf("%s %s Success for %d Day(s)", gmTitleCase(o1), who, days), nil
	}
	return fmt.Sprintf("Command %s was not founded!", gmTitleCase(o1)), nil
}

func (c *GameClient) TryGMCommand(text string) bool {
	t := strings.TrimSpace(text)
	if !strings.HasPrefix(t, ":") {
		return false
	}
	p := c.Player
	if p == nil {
		return false
	}
	name := t[1:]
	var rawArgs string
	if sp := strings.IndexAny(name, " \t"); sp >= 0 {
		rawArgs = name[sp+1:]
		name = name[:sp]
	}
	name = strings.ToLower(name)
	var cmd *gmCommand
	for _, entry := range gmBuildCommands() {
		if entry.name == name {
			cp := entry
			cmd = &cp
			break
		}
	}
	if cmd == nil || !gmHasPermission(p, cmd.permission) {
		return false
	}
	// Refresh live DB access_level when DB is present (fail-closed)
	if c.Mgr.DB != nil && c.Mgr.DB.Pool != nil {
		if row, err := shared.QueryOneMap(c.Ctx(), c.Mgr.DB.Pool, `SELECT access_level FROM accounts WHERE player_id=$1`, p.PlayerID); err == nil && row != nil {
			p.Access = shared.AsInt(row["access_level"])
		}
	}
	if !gmHasPermission(p, cmd.permission) {
		return false
	}
	var args []string
	var quoted []bool
	if name == "player" {
		args, quoted = gmTokenize(rawArgs)
	} else {
		args = strings.Fields(rawArgs)
		quoted = make([]bool, len(args))
	}
	res, err := cmd.exec(c, args, quoted)
	if err != nil {
		c.SendSystemChat("Command failed: " + err.Error())
		return true
	}
	if res != "" {
		c.SendSystemChat(res)
	}
	return true
}

