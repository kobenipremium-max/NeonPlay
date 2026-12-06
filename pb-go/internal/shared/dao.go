package shared

import (
	"context"
	"fmt"
	"log"
	"math"
	"strconv"
	"strings"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgtype"
	"github.com/jackc/pgx/v5/pgxpool"
)

func QueryMaps(ctx context.Context, pool *pgxpool.Pool, sql string, args ...any) ([]map[string]any, error) {
	return queryMaps(ctx, pool, sql, args...)
}

func QueryOneMap(ctx context.Context, pool *pgxpool.Pool, sql string, args ...any) (map[string]any, error) {
	return queryOneMap(ctx, pool, sql, args...)
}

func queryMaps(ctx context.Context, pool *pgxpool.Pool, sql string, args ...any) ([]map[string]any, error) {
	rows, err := pool.Query(ctx, sql, args...)
	if err != nil {
		return nil, err
	}
	defer rows.Close()
	fds := rows.FieldDescriptions()
	var out []map[string]any
	for rows.Next() {
		vals, err := rows.Values()
		if err != nil {
			return nil, err
		}
		m := make(map[string]any, len(fds))
		for i, fd := range fds {
			m[string(fd.Name)] = vals[i]
		}
		out = append(out, m)
	}
	if err := rows.Err(); err != nil {
		return nil, err
	}
	return out, nil
}

func queryOneMap(ctx context.Context, pool *pgxpool.Pool, sql string, args ...any) (map[string]any, error) {
	rows, err := queryMaps(ctx, pool, sql, args...)
	if err != nil || len(rows) == 0 {
		return nil, err
	}
	return rows[0], nil
}

func Col(row map[string]any, name string) any {
	if v, ok := row[name]; ok {
		return v
	}
	for k, v := range row {
		if strings.EqualFold(k, name) {
			return v
		}
	}
	return nil
}

func AsInt(v any) int {
	return int(AsInt64(v))
}

func AsU32(v any) uint32 {
	return uint32(AsInt64(v))
}

func AsInt64(v any) int64 {
	switch t := v.(type) {
	case nil:
		return 0
	case int:
		return int64(t)
	case int8:
		return int64(t)
	case int16:
		return int64(t)
	case int32:
		return int64(t)
	case int64:
		return t
	case uint:
		return int64(t)
	case uint8:
		return int64(t)
	case uint16:
		return int64(t)
	case uint32:
		return int64(t)
	case uint64:
		return int64(t)
	case float32:
		return int64(t)
	case float64:
		return int64(t)
	case bool:
		if t {
			return 1
		}
		return 0
	case pgtype.Numeric:
		if !t.Valid {
			return 0
		}
		f, _ := t.Float64Value()
		return int64(f.Float64)
	case string:
		s := strings.TrimSpace(t)
		if s == "" {
			return 0
		}
		n, err := strconv.ParseInt(s, 10, 64)
		if err == nil {
			return n
		}
		if f, err := strconv.ParseFloat(s, 64); err == nil {
			return int64(f)
		}
		return 0
	default:
		s := fmt.Sprint(t)
		n, _ := strconv.ParseInt(strings.TrimSpace(s), 10, 64)
		return n
	}
}

func AsUint64(v any) uint64 {
	switch t := v.(type) {
	case nil:
		return 0
	case uint64:
		return t
	case int64:
		return uint64(t)
	case string:
		s := strings.TrimSpace(t)
		if s == "" {
			return 0
		}
		if strings.HasPrefix(s, "-") {
			n, _ := strconv.ParseInt(s, 10, 64)
			return uint64(n)
		}
		u, err := strconv.ParseUint(s, 10, 64)
		if err == nil {
			return u
		}
		return 0
	default:
		return uint64(AsInt64(v))
	}
}

func AsStr(v any) string {
	if v == nil {
		return ""
	}
	switch t := v.(type) {
	case string:
		return t
	case []byte:
		return string(t)
	default:
		return fmt.Sprint(t)
	}
}

func AsBool(v any) bool {
	switch t := v.(type) {
	case bool:
		return t
	case int64:
		return t != 0
	case int32:
		return t != 0
	case int:
		return t != 0
	case string:
		return strings.EqualFold(strings.TrimSpace(t), "true") || t == "1"
	default:
		return strings.EqualFold(AsStr(v), "true")
	}
}

func AsBytes(v any) []byte {
	if v == nil {
		return nil
	}
	if b, ok := v.([]byte); ok {
		return b
	}
	return nil
}

func UpdateDB(ctx context.Context, pool *pgxpool.Pool, table, keyCol string, keyVal any, cols []string, vals []any) bool {
	if len(cols) == 0 {
		return false
	}
	parts := make([]string, len(cols))
	args := make([]any, len(vals)+1)
	for i, c := range cols {
		parts[i] = fmt.Sprintf("%s=$%d", c, i+1)
		args[i] = vals[i]
	}
	args[len(vals)] = keyVal
	sql := fmt.Sprintf("UPDATE %s SET %s WHERE %s=$%d", table, strings.Join(parts, ", "), keyCol, len(vals)+1)
	if _, err := pool.Exec(ctx, sql, args...); err != nil {
		log.Printf("[dao] UpdateDB %s: %v", table, err)
		return false
	}
	return true
}

func Update1(ctx context.Context, pool *pgxpool.Pool, table, col string, val any, keyCol string, keyVal any) bool {
	return UpdateDB(ctx, pool, table, keyCol, keyVal, []string{col}, []any{val})
}

func AddMoney(ctx context.Context, pool *pgxpool.Pool, a *Account, gold, cash, tags int) bool {
	if gold == 0 && cash == 0 && tags == 0 {
		return true
	}
	var g, c, t int
	err := pool.QueryRow(ctx,
		`UPDATE accounts SET gold = gold + $1::int, cash = cash + $2::int, tags = tags + $3::int
		 WHERE player_id = $4 AND ($1::int >= 0 OR gold >= -$1::int) AND ($2::int >= 0 OR cash >= -$2::int) AND ($3::int >= 0 OR tags >= -$3::int)
		 RETURNING gold, cash, tags`,
		gold, cash, tags, a.PlayerID).Scan(&g, &c, &t)
	if err == nil {
		a.Gold = g
		a.Cash = c
		a.Tags = t
		return true
	}
	if err == pgx.ErrNoRows {
		if err2 := pool.QueryRow(ctx, `SELECT gold, cash, tags FROM accounts WHERE player_id = $1`, a.PlayerID).Scan(&g, &c, &t); err2 == nil {
			a.Gold = g
			a.Cash = c
			a.Tags = t
		}
		return false
	}
	log.Printf("[dao] addMoney %d (%d/%d/%d): %v", a.PlayerID, gold, cash, tags, err)
	return false
}

func DeleteDB(ctx context.Context, pool *pgxpool.Pool, table, col string, values []int64, col2 string, val2 any) bool {
	sql := fmt.Sprintf("DELETE FROM %s WHERE %s = ANY($1) AND %s=$2", table, col, col2)
	if _, err := pool.Exec(ctx, sql, values, val2); err != nil {
		log.Printf("[dao] DeleteDB %s: %v", table, err)
		return false
	}
	return true
}

func tryExec(ctx context.Context, pool *pgxpool.Pool, what, sql string, args ...any) bool {
	if _, err := pool.Exec(ctx, sql, args...); err != nil {
		log.Printf("[dao] %s: %v", what, err)
		return false
	}
	return true
}

func ApplyAccountRow(a *Account, x map[string]any) {
	a.PlayerID = AsInt64(x["player_id"])
	a.Username = AsStr(x["username"])
	a.Password = AsStr(x["password"])
	a.Email = AsStr(x["email"])
	a.Age = AsInt(x["age"])
	a.IP4Address = AsStr(x["ip4_address"])
	a.MacAddress = AsStr(x["mac_address"])
	a.Nickname = AsStr(x["nickname"])
	a.NickColor = AsInt(x["nick_color"])
	a.Rank = AsInt(x["rank"])
	a.Exp = AsInt(x["experience"])
	a.Gold = AsInt(x["gold"])
	a.Cash = AsInt(x["cash"])
	a.CafePC = AsInt(x["pc_cafe"])
	a.Access = AsInt(x["access_level"])
	a.IsOnline = AsBool(x["online"])
	a.ClanID = AsInt(x["clan_id"])
	a.ClanAccess = AsInt(x["clan_access"])
	a.ClanDate = AsU32(x["clan_date"])
	a.Effects = AsUint64(x["coupon_effect"])
	a.Status.SetData(AsU32(x["status"]))
	a.LastRankUpDate = AsU32(x["last_rank_update"])
	a.BanObjectID = AsInt64(x["ban_object_id"])
	a.Ribbon = AsInt(x["ribbon"])
	a.Ensign = AsInt(x["ensign"])
	a.Medal = AsInt(x["medal"])
	a.MasterMedal = AsInt(x["master_medal"])
	a.Tags = AsInt(x["tags"])
	a.InventoryPlus = AsInt(x["inventory_plus"])
	a.CountryFlags = AsInt(x["country_flags"])
	a.Token = AsStr(x["token"])
}

func GetAccountDB(ctx context.Context, pool *pgxpool.Pool, by string, val any, searchFlag int, authSide bool, now time.Time) (*Account, error) {
	switch by {
	case "player_id":
		if AsInt64(val) == 0 {
			return nil, nil
		}
	case "token", "nickname":
		if AsStr(val) == "" {
			return nil, nil
		}
	default:
		return nil, fmt.Errorf("invalid lookup column: %s", by)
	}
	sql := fmt.Sprintf("SELECT * FROM accounts WHERE %s=$1 LIMIT 1", by)
	x, err := queryOneMap(ctx, pool, sql, val)
	if err != nil || x == nil {
		return nil, err
	}
	a := NewAccount(now)
	a.AuthSide = authSide
	a.PlayerID = AsInt64(x["player_id"])
	if err := GetAccountInfos(ctx, pool, a, searchFlag); err != nil {
		return nil, err
	}
	ApplyAccountRow(a, x)
	return a, nil
}

func GetAccountInfos(ctx context.Context, pool *pgxpool.Pool, a *Account, loadType int) error {
	if !(loadType > 0 || a.PlayerID > 0) {
		return nil
	}
	if loadType&1 != 0 {
		LoadPlayerEquipments(ctx, pool, a)
	}
	if loadType&2 != 0 {
		LoadPlayerCharacters(ctx, pool, a)
	}
	if loadType&4 != 0 {
		LoadPlayerStatistic(ctx, pool, a)
	}
	if loadType&8 != 0 {
		LoadPlayerTitles(ctx, pool, a)
	}
	if loadType&16 != 0 {
		LoadPlayerBonus(ctx, pool, a)
	}
	if loadType&32 != 0 {
		LoadPlayerFriend(ctx, pool, a)
	}
	if loadType&64 != 0 {
		LoadPlayerEvent(ctx, pool, a)
	}
	if loadType&128 != 0 {
		LoadPlayerConfig(ctx, pool, a)
	}
	if loadType&256 != 0 {
		LoadPlayerFriend(ctx, pool, a)
	}
	if loadType&512 != 0 {
		LoadPlayerQuickstarts(ctx, pool, a)
	}
	if loadType&1024 != 0 {
		LoadPlayerReport(ctx, pool, a)
	}
	if loadType&2048 != 0 {
		LoadPlayerBattlepass(ctx, pool, a)
	}
	if (loadType & 4096) != 4096 {
		LoadPlayerCompetitive(ctx, pool, a)
	}
	return nil
}

func getOrCreate(ctx context.Context, pool *pgxpool.Pool, table string, owner int64, what string, insertSQL string) map[string]any {
	x, err := queryOneMap(ctx, pool, fmt.Sprintf("SELECT * FROM %s WHERE owner_id=$1", table), owner)
	if err != nil {
		log.Printf("[dao] SELECT %s: %v", table, err)
		return nil
	}
	if x != nil {
		return x
	}
	if insertSQL == "" {
		insertSQL = fmt.Sprintf("INSERT INTO %s(owner_id) VALUES($1)", table)
	}
	if !tryExec(ctx, pool, "Create "+table, insertSQL, owner) {
		log.Printf("[dao] There was an error when creating %s!", what)
	}
	return nil
}

func LoadPlayerEquipments(ctx context.Context, pool *pgxpool.Pool, a *Account) {
	x := getOrCreate(ctx, pool, "player_equipments", a.PlayerID, "Player Equipment", "")
	if x == nil {
		return
	}
	e := NewPlayerEquipment()
	e.WeaponPrimary = AsInt(x["weapon_primary"])
	e.WeaponSecondary = AsInt(x["weapon_secondary"])
	e.WeaponMelee = AsInt(x["weapon_melee"])
	e.WeaponExplosive = AsInt(x["weapon_explosive"])
	e.WeaponSpecial = AsInt(x["weapon_special"])
	e.CharaRedID = AsInt(x["chara_red_side"])
	e.CharaBlueID = AsInt(x["chara_blue_side"])
	e.DinoItem = AsInt(x["dino_item_chara"])
	e.PartHead = AsInt(x["part_head"])
	e.PartFace = AsInt(x["part_face"])
	e.PartJacket = AsInt(x["part_jacket"])
	e.PartPocket = AsInt(x["part_pocket"])
	e.PartGlove = AsInt(x["part_glove"])
	e.PartBelt = AsInt(x["part_belt"])
	e.PartHolster = AsInt(x["part_holster"])
	e.PartSkin = AsInt(x["part_skin"])
	e.BeretItem = AsInt(x["beret_item_part"])
	e.AccessoryID = AsInt(x["accesory_id"])
	e.SprayID = AsInt(x["spray_id"])
	e.NameCardID = AsInt(x["namecard_id"])
	for i := 0; i < 6; i++ {
		e.Emoticons[i] = AsInt(x[fmt.Sprintf("emoticon_%d", i)])
	}
	a.Equipment = e
}

func LoadPlayerCharacters(ctx context.Context, pool *pgxpool.Pool, a *Account) {
	rows, err := queryMaps(ctx, pool, `SELECT * FROM player_characters WHERE owner_id=$1 ORDER BY slot ASC`, a.PlayerID)
	if err != nil || len(rows) == 0 {
		return
	}
	chars := make([]*CharacterModel, 0, len(rows))
	for _, x := range rows {
		chars = append(chars, &CharacterModel{
			ObjectID:   AsInt64(x["object_id"]),
			ID:         AsInt(x["id"]),
			Slot:       AsInt(x["slot"]),
			Name:       AsStr(x["name"]),
			CreateDate: AsU32(x["create_date"]),
			PlayTime:   AsU32(x["playtime"]),
		})
	}
	a.Character.Characters = chars
}

type statTableMeta struct {
	table string
	cols  map[string]string
}

var StatTables = map[StatKind]statTableMeta{
	StatBasic: {
		table: "player_stat_basics",
		cols: map[string]string{
			"matches": "matches", "matchWins": "match_wins", "matchLoses": "match_loses", "matchDraws": "match_draws",
			"killsCount": "kills_count", "deathsCount": "deaths_count", "headshotsCount": "headshots_count",
			"assistsCount": "assists_count", "escapesCount": "escapes_count", "mvpCount": "mvp_count",
			"totalMatchesCount": "total_matches", "totalKillsCount": "total_kills",
		},
	},
	StatSeason: {
		table: "player_stat_seasons",
		cols: map[string]string{
			"matches": "matches", "matchWins": "match_wins", "matchLoses": "match_loses", "matchDraws": "match_draws",
			"killsCount": "kills_count", "deathsCount": "deaths_count", "headshotsCount": "headshots_count",
			"assistsCount": "assists_count", "escapesCount": "escapes_count", "mvpCount": "mvp_count",
			"totalMatchesCount": "total_matches", "totalKillsCount": "total_kills",
		},
	},
	StatClan: {
		table: "player_stat_clans",
		cols:  map[string]string{"matches": "clan_matches", "matchWins": "clan_match_wins", "matchLoses": "clan_match_loses"},
	},
	StatDaily: {
		table: "player_stat_dailies",
		cols: map[string]string{
			"matches": "matches", "matchWins": "match_wins", "matchLoses": "match_loses", "matchDraws": "match_draws",
			"killsCount": "kills_count", "deathsCount": "deaths_count", "headshotsCount": "headshots_count",
			"expGained": "exp_gained", "pointGained": "point_gained", "playtime": "playtime",
		},
	},
	StatWeapon: {
		table: "player_stat_weapons",
		cols: map[string]string{
			"assaultKills": "assault_rifle_kills", "assaultDeaths": "assault_rifle_deaths",
			"smgKills": "sub_machine_gun_kills", "smgDeaths": "sub_machine_gun_deaths",
			"sniperKills": "sniper_rifle_kills", "sniperDeaths": "sniper_rifle_deaths",
			"machinegunKills": "machine_gun_kills", "machinegunDeaths": "machine_gun_deaths",
			"shotgunKills": "shot_gun_kills", "shotgunDeaths": "shot_gun_deaths",
		},
	},
	StatAcemode: {
		table: "player_stat_acemodes",
		cols: map[string]string{
			"matches": "matches", "matchWins": "match_wins", "matchLoses": "match_loses",
			"kills": "kills_count", "deaths": "deaths_count", "headshots": "headshots_count",
			"assists": "assists_count", "escapes": "escapes_count", "winstreaks": "winstreaks_count",
		},
	},
	StatBattlecup: {
		table: "player_stat_battlecups",
		cols: map[string]string{
			"matches": "matches", "matchWins": "match_wins", "matchLoses": "match_loses",
			"killsCount": "kills_count", "deathsCount": "deaths_count", "headshotsCount": "headshots_count",
			"assistsCount": "assists_count", "escapesCount": "escapes_count",
		},
	},
	StatMercenary: {
		table: "player_stat_mercenaries",
		cols: map[string]string{
			"matches": "matches", "matchWins": "match_wins", "matchLoses": "match_loses", "dropsCount": "drops_count",
			"killsCount": "kills_count", "deathsCount": "deaths_count", "headshotsCount": "headshots_count", "assistsCount": "assists_count",
		},
	},
}

func StatTable(k StatKind) string        { return StatTables[k].table }
func StatColumn(k StatKind, f string) string { return StatTables[k].cols[f] }

var statLoadOrder = []StatKind{StatBasic, StatSeason, StatClan, StatDaily, StatWeapon, StatAcemode, StatMercenary, StatBattlecup}

func LoadPlayerStatistic(ctx context.Context, pool *pgxpool.Pool, a *Account) {
	for _, k := range statLoadOrder {
		meta := StatTables[k]
		x := getOrCreate(ctx, pool, meta.table, a.PlayerID, "Player "+string(k)+" Statistic", "")
		if x == nil {
			continue
		}
		s := NewStat(k)
		for f, col := range meta.cols {
			s[f] = AsInt(x[col])
		}
		if k == StatDaily {
			s["playtime"] = int(AsU32(x["playtime"]))
		}
		a.Statistic.SetByKind(k, s)
	}
}

func LoadPlayerTitles(ctx context.Context, pool *pgxpool.Pool, a *Account) {
	x := getOrCreate(ctx, pool, "player_titles", a.PlayerID, "Player Title", "")
	if x == nil {
		return
	}
	t := NewPlayerTitles()
	t.Equiped1 = AsInt(x["equip_slot1"])
	t.Equiped2 = AsInt(x["equip_slot2"])
	t.Equiped3 = AsInt(x["equip_slot3"])
	t.Flags = AsUint64(x["flags"])
	t.Slots = AsInt(x["slots"])
	a.Title = t
}

func LoadPlayerBonus(ctx context.Context, pool *pgxpool.Pool, a *Account) {
	x := getOrCreate(ctx, pool, "player_bonus", a.PlayerID, "Player Bonus", "")
	if x == nil {
		return
	}
	b := NewPlayerBonus()
	b.Bonuses = AsInt(x["bonuses"])
	b.CrosshairColor = AsInt(x["crosshair_color"])
	b.FreePass = AsInt(x["free_pass"])
	b.FakeRank = AsInt(x["fake_rank"])
	b.FakeNick = AsStr(x["fake_nick"])
	b.MuzzleColor = AsInt(x["muzzle_color"])
	b.NickBorderColor = AsInt(x["nick_border_color"])
	a.Bonus = b
}

func LoadPlayerFriend(ctx context.Context, pool *pgxpool.Pool, a *Account) {
	rows, err := queryMaps(ctx, pool, `SELECT * FROM player_friends WHERE owner_id=$1 ORDER BY id`, a.PlayerID)
	if err != nil || len(rows) == 0 {
		return
	}
	out := make([]FriendModel, 0, len(rows))
	for _, x := range rows {
		out = append(out, FriendModel{
			PlayerID: AsInt64(x["id"]),
			ObjectID: AsInt64(x["object_id"]),
			State:    AsInt(x["state"]),
			Removed:  AsBool(x["removed"]),
		})
	}
	a.Friends = out
}

func LoadPlayerEvent(ctx context.Context, pool *pgxpool.Pool, a *Account) {
	x, err := queryOneMap(ctx, pool,
		`SELECT owner_id, last_visit_check_day, last_visit_seq_type, last_visit_date, last_xmas_date, last_playtime_date, last_playtime_value,
		        last_playtime_finish, last_login_date, last_quest_date, last_quest_finish, current_playtime_event_id, playtime_completed_levels,
		        last_visit_reward_day FROM player_events WHERE owner_id = $1`, a.PlayerID)
	if err != nil {
		log.Printf("[dao] LoadPlayerEvent: %v", err)
		return
	}
	if x == nil {
		if !tryExec(ctx, pool, "CreatePlayerEventDB", `INSERT INTO player_events (owner_id) VALUES ($1)`, a.PlayerID) {
			log.Printf("[dao] There was an error when creating Player Event!")
		}
		return
	}
	a.Event = &PlayerEvent{
		LastVisitCheckDay:       AsInt(x["last_visit_check_day"]),
		LastVisitSeqType:        AsInt(x["last_visit_seq_type"]),
		LastVisitDate:           AsU32(x["last_visit_date"]),
		LastXmasDate:            AsU32(x["last_xmas_date"]),
		LastPlaytimeDate:        AsU32(x["last_playtime_date"]),
		LastPlaytimeValue:       AsInt(x["last_playtime_value"]),
		LastPlaytimeFinish:      AsInt(x["last_playtime_finish"]),
		LastLoginDate:           AsU32(x["last_login_date"]),
		LastQuestDate:           AsU32(x["last_quest_date"]),
		LastQuestFinish:         AsInt(x["last_quest_finish"]),
		CurrentPlaytimeEventID:  AsInt(x["current_playtime_event_id"]),
		PlaytimeCompletedLevels: AsStr(x["playtime_completed_levels"]),
		LastVisitRewardDay:      AsInt(x["last_visit_reward_day"]),
	}
}

func LoadPlayerConfig(ctx context.Context, pool *pgxpool.Pool, a *Account) {
	x := getOrCreate(ctx, pool, "player_configs", a.PlayerID, "Player Config", "")
	if x == nil {
		return
	}
	c := NewPlayerConfig()
	c.Config = AsInt(x["configs"])
	c.ShowBlood = AsInt(x["show_blood"])
	c.Crosshair = AsInt(x["crosshair"])
	c.HandPosition = AsInt(x["hand_pos"])
	c.AudioSFX = AsInt(x["audio_sfx"])
	c.AudioBGM = AsInt(x["audio_bgm"])
	c.AudioEnable = AsInt(x["audio_enable"])
	c.Sensitivity = AsInt(x["sensitivity"])
	c.PointOfView = AsInt(x["pov_size"])
	c.InvertMouse = AsInt(x["invert_mouse"])
	c.EnableInviteMsg = AsInt(x["enable_invite"])
	c.EnableWhisperMsg = AsInt(x["enable_whisper"])
	c.Macro = AsInt(x["macro_enable"])
	c.Macro1 = AsStr(x["macro1"])
	c.Macro2 = AsStr(x["macro2"])
	c.Macro3 = AsStr(x["macro3"])
	c.Macro4 = AsStr(x["macro4"])
	c.Macro5 = AsStr(x["macro5"])
	c.Nations = AsInt(x["nations"])
	if keys := AsBytes(x["keyboard_keys"]); len(keys) > 0 {
		copy(c.KeyboardKeys[:], keys)
	}
	a.Config = c
}

func LoadPlayerQuickstarts(ctx context.Context, pool *pgxpool.Pool, a *Account) {
	x := getOrCreate(ctx, pool, "player_quickstarts", a.PlayerID, "Player Quickstarts", "")
	if x == nil {
		return
	}
	q := make([]QuickstartModel, 0, 3)
	for i := 0; i < 3; i++ {
		q = append(q, QuickstartModel{
			MapID:        AsInt(x[fmt.Sprintf("list%d_map_id", i)]) & 0xff,
			Rule:         AsInt(x[fmt.Sprintf("list%d_map_rule", i)]) & 0xff,
			StageOptions: AsInt(x[fmt.Sprintf("list%d_map_stage", i)]) & 0xff,
			Type:         AsInt(x[fmt.Sprintf("list%d_map_type", i)]) & 0xff,
		})
	}
	a.Quickjoins = q
}

func LoadPlayerReport(ctx context.Context, pool *pgxpool.Pool, a *Account) {
	x := getOrCreate(ctx, pool, "player_reports", a.PlayerID, "Player Report", "")
	if x == nil {
		return
	}
	a.Report = &PlayerReport{
		TicketCount:   AsInt(x["ticket_count"]),
		ReportedCount: AsInt(x["reported_count"]),
	}
}

func LoadPlayerBattlepass(ctx context.Context, pool *pgxpool.Pool, a *Account) {
	x := getOrCreate(ctx, pool, "player_battlepass", a.PlayerID, "Player Battlepass", `INSERT INTO player_battlepass VALUES($1)`)
	if x == nil {
		return
	}
	a.Battlepass = &PlayerBattlepass{
		BattlepassID:           AsInt(x["battlepass_id"]),
		BattlepassPremiumLevel: AsInt(x["battlepass_premium_levels"]),
		BattlepassNormalLevel:  AsInt(x["battlepass_normal_levels"]),
		HavePremium:            AsBool(x["battlepass_premium"]),
		EarnedPoints:           AsInt(x["earned_points"]),
		DailyPoints:            AsInt(x["points"]),
		LastRecord:             AsU32(x["last_record"]),
	}
}

func LoadPlayerCompetitive(ctx context.Context, pool *pgxpool.Pool, a *Account) {
	x := getOrCreate(ctx, pool, "player_competitive", a.PlayerID, "Player Competitive", `INSERT INTO player_competitive VALUES($1)`)
	if x == nil {
		return
	}
	a.Competitive = &PlayerCompetitive{
		Level:  AsInt(x["level"]),
		Points: AsInt(x["points"]),
	}
}

func GetPlayerInventoryItems(ctx context.Context, pool *pgxpool.Pool, owner int64) ([]*ItemsModel, error) {
	if owner == 0 {
		return nil, nil
	}
	rows, err := queryMaps(ctx, pool, `SELECT * FROM player_items WHERE owner_id=$1 ORDER BY object_id ASC`, owner)
	if err != nil {
		return nil, err
	}
	out := make([]*ItemsModel, 0, len(rows))
	for _, x := range rows {
		it := NewItemsModel(AsInt(x["id"]), AsStr(x["name"]), AsInt(x["equip"]), AsU32(x["count"]))
		it.ObjectID = AsInt64(x["object_id"])
		out = append(out, it)
	}
	return out, nil
}

func CreatePlayerCharacter(ctx context.Context, pool *pgxpool.Pool, c *CharacterModel, owner int64) bool {
	if owner == 0 {
		return false
	}
	var oid int64
	err := pool.QueryRow(ctx,
		`INSERT INTO player_characters(owner_id, id, slot, name, create_date, playtime) VALUES($1, $2, $3, $4, $5, $6) RETURNING object_id`,
		owner, c.ID, c.Slot, c.Name, int64(c.CreateDate), int64(c.PlayTime)).Scan(&oid)
	if err != nil {
		log.Printf("[dao] CreatePlayerCharacter: %v", err)
		return false
	}
	c.ObjectID = oid
	return true
}

func UpdatePlayerCharacter(ctx context.Context, pool *pgxpool.Pool, slot int, objectID, owner int64) bool {
	return tryExec(ctx, pool, "UpdatePlayerCharacter", `UPDATE player_characters SET slot=$1 WHERE object_id=$2 AND owner_id=$3`, slot, objectID, owner)
}

func DeletePlayerCharacter(ctx context.Context, pool *pgxpool.Pool, objectID, owner int64) bool {
	return tryExec(ctx, pool, "DeletePlayerCharacter", `DELETE FROM player_characters WHERE object_id=$1 AND owner_id=$2`, objectID, owner)
}

func GetPlayerMissionsDB(ctx context.Context, pool *pgxpool.Pool, owner int64) *PlayerMissions {
	if owner == 0 {
		return nil
	}
	head, err := queryOneMap(ctx, pool, `SELECT current_mission FROM player_missions WHERE owner_id=$1`, owner)
	if err != nil || head == nil {
		return nil
	}
	m := NewPlayerMissions()
	m.ActualMission = AsInt(head["current_mission"])
	rows, err := queryMaps(ctx, pool, `SELECT slot, card_set_id, current_card, progress FROM player_mission_slots WHERE owner_id=$1`, owner)
	if err == nil {
		for _, x := range rows {
			slot := AsInt(x["slot"])
			if slot < 0 || slot >= MissionSlots {
				continue
			}
			t := m.At(slot)
			t.CardSetID = AsInt(x["card_set_id"])
			t.CurrentCard = AsInt(x["current_card"])
			if prog := AsBytes(x["progress"]); len(prog) > 0 {
				copy(t.Progress[:], prog)
			}
		}
	}
	if m.Current().IsEmpty() {
		m.ActualMission = m.FirstOwnedSlot()
	}
	return m
}

func UpdatePlayerMissionSlotProgress(ctx context.Context, pool *pgxpool.Pool, owner int64, slot int, progress []byte, currentCard, cardSetID int) bool {
	return tryExec(ctx, pool, "UpdatePlayerMissionSlotProgress",
		`INSERT INTO player_mission_slots(owner_id, slot, card_set_id, current_card, progress) VALUES($3, $4, $5, $2, $1)
		 ON CONFLICT (owner_id, slot) DO UPDATE SET progress=EXCLUDED.progress, current_card=EXCLUDED.current_card, card_set_id=EXCLUDED.card_set_id`,
		progress, currentCard, owner, slot, cardSetID)
}

func CreatePlayerMissionsDB(ctx context.Context, pool *pgxpool.Pool, owner int64) bool {
	return tryExec(ctx, pool, "CreatePlayerMissionsDB", `INSERT INTO player_missions(owner_id) VALUES($1)`, owner)
}

type VIPInfo struct {
	Address  string
	Benefit  string
	Expirate uint32
}

// PermanentVIPExpirate fits in uint32 yyMMddHHmm (2042-12-31 23:59) for non-expiring VIP upgrades.
const PermanentVIPExpirate uint32 = 4212312359

func GetPlayerVIP(ctx context.Context, pool *pgxpool.Pool, owner int64) *VIPInfo {
	if pool == nil || owner <= 0 {
		return nil
	}
	x, err := queryOneMap(ctx, pool, `SELECT * FROM player_vip WHERE owner_id=$1`, owner)
	if err != nil || x == nil {
		return nil
	}
	return &VIPInfo{
		Address:  AsStr(x["registered_ip"]),
		Benefit:  AsStr(x["last_benefit"]),
		Expirate: AsU32(x["expirate"]),
	}
}

func UpsertPlayerVIP(ctx context.Context, pool *pgxpool.Pool, owner int64, benefit string, expirate uint32) bool {
	if pool == nil || owner <= 0 {
		return false
	}
	if expirate == 0 {
		expirate = PermanentVIPExpirate
	}
	return tryExec(ctx, pool, "UpsertPlayerVIP", `
		INSERT INTO player_vip (owner_id, registered_ip, last_benefit, expirate)
		VALUES ($1, '', $2, $3)
		ON CONFLICT (owner_id) DO UPDATE
		   SET last_benefit = CASE WHEN EXCLUDED.last_benefit <> '' THEN EXCLUDED.last_benefit ELSE player_vip.last_benefit END,
		       expirate = GREATEST(player_vip.expirate, EXCLUDED.expirate)`,
		owner, benefit, int64(expirate))
}

func DeletePlayerVIP(ctx context.Context, pool *pgxpool.Pool, owner int64) bool {
	if pool == nil || owner <= 0 {
		return false
	}
	return tryExec(ctx, pool, "DeletePlayerVIP", `DELETE FROM player_vip WHERE owner_id=$1`, owner)
}

func UpdatePlayerBonus(ctx context.Context, pool *pgxpool.Pool, owner int64, bonuses, freePass int) bool {
	return tryExec(ctx, pool, "UpdatePlayerBonus", `UPDATE player_bonus SET bonuses=$1, free_pass=$2 WHERE owner_id=$3`, bonuses, freePass, owner)
}

func GetClanPlayers(ctx context.Context, pool *pgxpool.Pool, clanID int) int {
	if clanID == 0 {
		return 0
	}
	x, err := queryOneMap(ctx, pool, `SELECT COUNT(*) AS n FROM accounts WHERE clan_id=$1`, clanID)
	if err != nil || x == nil {
		return 0
	}
	return AsInt(x["n"])
}

func GetClanDB(ctx context.Context, pool *pgxpool.Pool, clanID int) ClanModel {
	def := DefaultClanModel()
	if clanID <= 0 {
		return def
	}
	x, err := queryOneMap(ctx, pool, `SELECT * FROM system_clan WHERE id=$1`, clanID)
	if err != nil || x == nil || AsInt(x["id"]) == 0 {
		return def
	}
	cid := AsInt(x["id"])
	n := GetClanPlayers(ctx, pool, cid)
	unit := 0
	switch {
	case n >= 250:
		unit = 7
	case n >= 200:
		unit = 6
	case n >= 150:
		unit = 5
	case n >= 100:
		unit = 4
	case n >= 50:
		unit = 3
	case n >= 30:
		unit = 2
	case n >= 10:
		unit = 1
	}
	return ClanModel{
		ID:        cid,
		Rank:      AsInt(x["rank"]) & 0xff,
		Exp:       AsInt(x["exp"]),
		Name:      AsStr(x["name"]),
		OwnerID:   AsInt64(x["owner_id"]),
		Logo:      AsU32(x["logo"]),
		NameColor: AsInt(x["name_color"]) & 0xff,
		Effect:    AsInt(x["effects"]) & 0xff,
		Unit:      unit,
	}
}

func clampInt32Add(a, b int64) int64 {
	res := a + b
	if res > math.MaxInt32 {
		return math.MaxInt32
	}
	if res < math.MinInt32 {
		return math.MinInt32
	}
	return res
}
