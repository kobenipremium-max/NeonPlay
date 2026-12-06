package web

import (
	"context"
	"crypto/hmac"
	"crypto/sha256"
	"encoding/base64"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net/http"
	"strconv"
	"strings"
	"time"

	"github.com/jackc/pgx/v5"

	"pb-go/internal/db"
	"pb-go/internal/shared"
)

const (
	gmLevelMod   = 50
	gmLevelAdmin = 100
)

type gmActor struct {
	PlayerID    int64  `json:"playerId"`
	Username    string `json:"username"`
	Nickname    string `json:"nickname"`
	AccessLevel int    `json:"accessLevel"`
	RoleName    string `json:"roleName"`
}

type gmTokenPayload struct {
	PlayerID int64 `json:"pid"`
	Exp      int64 `json:"exp"`
}

func gmRoleName(level int) string {
	switch {
	case level >= gmLevelAdmin:
		return "Admin / GameMaster"
	case level >= gmLevelMod:
		return "Moderator"
	default:
		return "Normal"
	}
}

func readGMJSON(r *http.Request, dst any) error {
	raw, err := io.ReadAll(io.LimitReader(r.Body, 65536))
	if err != nil {
		return &db.APIError{Status: 400, Message: "invalid body"}
	}
	if len(raw) == 0 {
		raw = []byte("{}")
	}
	if err := json.Unmarshal(raw, dst); err != nil {
		return &db.APIError{Status: 400, Message: "invalid JSON body"}
	}
	return nil
}

func (g *Gateway) issueGMToken(pid int64) (string, error) {
	p := gmTokenPayload{
		PlayerID: pid,
		Exp:      time.Now().Add(24 * time.Hour).Unix(),
	}
	raw, err := json.Marshal(p)
	if err != nil {
		return "", err
	}
	b64 := base64.RawURLEncoding.EncodeToString(raw)
	mac := hmac.New(sha256.New, g.gmSecret)
	_, _ = mac.Write([]byte(b64))
	sig := base64.RawURLEncoding.EncodeToString(mac.Sum(nil))
	return "gm." + b64 + "." + sig, nil
}

func (g *Gateway) verifyGMToken(tok string) (int64, bool) {
	parts := strings.Split(tok, ".")
	if len(parts) != 3 || parts[0] != "gm" {
		return 0, false
	}
	mac := hmac.New(sha256.New, g.gmSecret)
	_, _ = mac.Write([]byte(parts[1]))
	expectedSig := mac.Sum(nil)
	gotSig, err := base64.RawURLEncoding.DecodeString(parts[2])
	if err != nil || !hmac.Equal(gotSig, expectedSig) {
		return 0, false
	}
	raw, err := base64.RawURLEncoding.DecodeString(parts[1])
	if err != nil {
		return 0, false
	}
	var p gmTokenPayload
	if err := json.Unmarshal(raw, &p); err != nil || p.PlayerID <= 0 || time.Now().Unix() > p.Exp {
		return 0, false
	}
	return p.PlayerID, true
}

func (g *Gateway) authGMAccount(ctx context.Context, r *http.Request, minLevel int) (*gmActor, error) {
	hdr := r.Header.Get("Authorization")
	if !strings.HasPrefix(hdr, "Bearer ") {
		return nil, &db.APIError{Status: 401, Message: "Login GM diperlukan."}
	}
	tok := strings.TrimSpace(strings.TrimPrefix(hdr, "Bearer "))
	pid, ok := g.verifyGMToken(tok)
	if !ok {
		return nil, &db.APIError{Status: 401, Message: "Sesi GM tidak valid atau sudah kedaluwarsa."}
	}
	var a gmActor
	err := g.db.Pool.QueryRow(ctx, `
		SELECT player_id, COALESCE(username,''), COALESCE(nickname,''), COALESCE(access_level,0)
		  FROM accounts
		 WHERE player_id = $1
		 LIMIT 1`, pid).Scan(&a.PlayerID, &a.Username, &a.Nickname, &a.AccessLevel)
	if err != nil {
		return nil, &db.APIError{Status: 401, Message: "Akun GM tidak ditemukan."}
	}
	if a.AccessLevel < gmLevelMod {
		return nil, &db.APIError{Status: 403, Message: "Akses ditolak: akun ini bukan Moderator/Admin."}
	}
	if a.AccessLevel < minLevel {
		return nil, &db.APIError{Status: 403, Message: "Fitur ini khusus Admin / GameMaster (access_level 100)."}
	}
	a.RoleName = gmRoleName(a.AccessLevel)
	return &a, nil
}

func (g *Gateway) writeGMAudit(ctx context.Context, actor *gmActor, action, target, detail string) {
	if g.db == nil || g.db.Pool == nil || actor == nil {
		return
	}
	_, _ = g.db.Pool.Exec(ctx, `
		INSERT INTO pb_gm_audit_log (actor_id, actor_nick, actor_level, action, target, detail)
		VALUES ($1, $2, $3, $4, $5, $6)`,
		actor.PlayerID, actor.Nickname, actor.AccessLevel, action, target, detail)
}

func (g *Gateway) handleGMAPI(w http.ResponseWriter, r *http.Request, pathname string) error {
	ctx := r.Context()
	ip := g.clientIP(r)
	if ip == "" {
		ip = "unknown"
	}

	// Public GM login endpoint (fail-closed password + access_level >= 50 verification)
	if r.Method == http.MethodPost && pathname == "/api/gm/login" {
		if g.isRateLimited("gmlogin:" + ip) {
			return &db.APIError{Status: 429, Message: "Terlalu banyak percobaan login. Tunggu 1 menit."}
		}
		var body struct {
			Username string `json:"username"`
			Password string `json:"password"`
		}
		if err := readGMJSON(r, &body); err != nil {
			return err
		}
		uname := strings.TrimSpace(body.Username)
		if uname == "" || body.Password == "" {
			return &db.APIError{Status: 400, Message: "Username dan password wajib diisi."}
		}
		var storedHash string
		err := g.db.Pool.QueryRow(ctx, `SELECT password_hash FROM account_api_credentials WHERE username = $1`, uname).Scan(&storedHash)
		if err != nil || !db.VerifyPassword(body.Password, storedHash) {
			return &db.APIError{Status: 401, Message: "Username atau password salah."}
		}
		var actor gmActor
		err = g.db.Pool.QueryRow(ctx, `
			SELECT player_id, COALESCE(username,''), COALESCE(nickname,''), COALESCE(access_level,0)
			  FROM accounts
			 WHERE username = $1
			 LIMIT 1`, uname).Scan(&actor.PlayerID, &actor.Username, &actor.Nickname, &actor.AccessLevel)
		if err != nil {
			return &db.APIError{Status: 401, Message: "Akun tidak ditemukan."}
		}
		if actor.AccessLevel < gmLevelMod {
			return &db.APIError{Status: 403, Message: "Akun ini tidak memiliki akses Moderator atau Admin."}
		}
		actor.RoleName = gmRoleName(actor.AccessLevel)
		tok, err := g.issueGMToken(actor.PlayerID)
		if err != nil {
			return err
		}
		g.writeGMAudit(ctx, &actor, "gm.login", actor.Nickname, "ip="+ip)
		writeJSON(w, 200, map[string]any{
			"ok":    true,
			"token": tok,
			"actor": actor,
		})
		return nil
	}

	// Route prefix handling
	rest := strings.TrimPrefix(pathname, "/api/gm")
	switch {
	case r.Method == http.MethodGet && rest == "/me":
		actor, err := g.authGMAccount(ctx, r, gmLevelMod)
		if err != nil {
			return err
		}
		writeJSON(w, 200, map[string]any{"ok": true, "actor": actor})
		return nil

	case r.Method == http.MethodGet && rest == "/overview":
		if _, err := g.authGMAccount(ctx, r, gmLevelMod); err != nil {
			return err
		}
		return g.gmOverview(ctx, w)

	case r.Method == http.MethodPost && rest == "/broadcast":
		actor, err := g.authGMAccount(ctx, r, gmLevelMod)
		if err != nil {
			return err
		}
		return g.gmBroadcast(ctx, w, r, actor)

	case rest == "/players":
		if r.Method == http.MethodGet {
			if _, err := g.authGMAccount(ctx, r, gmLevelMod); err != nil {
				return err
			}
			return g.gmListPlayers(ctx, w, r)
		}
		if r.Method == http.MethodPost {
			actor, err := g.authGMAccount(ctx, r, gmLevelAdmin)
			if err != nil {
				return err
			}
			return g.gmCreatePlayer(ctx, w, r, actor)
		}

	case strings.HasPrefix(rest, "/players/"):
		return g.gmRoutePlayerSub(ctx, w, r, strings.TrimPrefix(rest, "/players/"))

	case r.Method == http.MethodGet && rest == "/shop/catalog":
		if _, err := g.authGMAccount(ctx, r, gmLevelMod); err != nil {
			return err
		}
		return g.gmListShopCatalog(ctx, w)

	case r.Method == http.MethodPost && rest == "/shop/bulk-visibility":
		actor, err := g.authGMAccount(ctx, r, gmLevelAdmin)
		if err != nil {
			return err
		}
		return g.gmBulkShopVisibility(ctx, w, r, actor)

	case r.Method == http.MethodPost && rest == "/shop/reload":
		actor, err := g.authGMAccount(ctx, r, gmLevelAdmin)
		if err != nil {
			return err
		}
		goods, items, notified := g.reloadShopHooks(ctx)
		g.writeGMAudit(ctx, actor, "shop.reload", "system_shop", fmt.Sprintf("goods=%d items=%d notified=%d", goods, items, notified))
		writeJSON(w, 200, map[string]any{
			"ok":       true,
			"goods":    goods,
			"items":    items,
			"notified": notified,
			"message":  fmt.Sprintf("Shop berhasil di-reload live (%d barang aktif, %d total entri, %d pemain online diperbarui).", goods, items, notified),
		})
		return nil

	case rest == "/shop":
		if r.Method == http.MethodGet {
			if _, err := g.authGMAccount(ctx, r, gmLevelMod); err != nil {
				return err
			}
			return g.gmListShop(ctx, w, r)
		}
		if r.Method == http.MethodPost {
			actor, err := g.authGMAccount(ctx, r, gmLevelAdmin)
			if err != nil {
				return err
			}
			return g.gmCreateShopItem(ctx, w, r, actor)
		}

	case strings.HasPrefix(rest, "/shop/"):
		actor, err := g.authGMAccount(ctx, r, gmLevelAdmin)
		if err != nil {
			return err
		}
		sub := strings.TrimPrefix(rest, "/shop/")
		if strings.HasSuffix(sub, "/visibility") {
			if r.Method != http.MethodPatch && r.Method != http.MethodPost {
				return &db.APIError{Status: 405, Message: "Method tidak diizinkan."}
			}
			itemIDStr := strings.TrimSuffix(sub, "/visibility")
			itemID, convErr := strconv.Atoi(itemIDStr)
			if convErr != nil || itemID <= 0 {
				return &db.APIError{Status: 400, Message: "itemId tidak valid."}
			}
			return g.gmToggleShopVisibility(ctx, w, r, actor, itemID)
		}
		itemID, convErr := strconv.Atoi(sub)
		if convErr != nil || itemID <= 0 {
			return &db.APIError{Status: 400, Message: "itemId tidak valid."}
		}
		if r.Method == http.MethodPut {
			return g.gmUpdateShopItem(ctx, w, r, actor, itemID)
		}
		if r.Method == http.MethodDelete {
			return g.gmDeleteShopItem(ctx, w, r, actor, itemID)
		}

	case rest == "/vip-catalog":
		if r.Method == http.MethodGet {
			if _, err := g.authGMAccount(ctx, r, gmLevelMod); err != nil {
				return err
			}
			return g.gmListVIPCatalog(ctx, w)
		}
		if r.Method == http.MethodPost {
			actor, err := g.authGMAccount(ctx, r, gmLevelAdmin)
			if err != nil {
				return err
			}
			return g.gmUpsertVIPItem(ctx, w, r, actor, 0)
		}

	case r.Method == http.MethodPost && rest == "/vip-catalog/seed":
		actor, err := g.authGMAccount(ctx, r, gmLevelAdmin)
		if err != nil {
			return err
		}
		return g.gmSeedVIPCatalog(ctx, w, actor)

	case strings.HasPrefix(rest, "/vip-catalog/"):
		actor, err := g.authGMAccount(ctx, r, gmLevelAdmin)
		if err != nil {
			return err
		}
		id, convErr := strconv.Atoi(strings.TrimPrefix(rest, "/vip-catalog/"))
		if convErr != nil || id <= 0 {
			return &db.APIError{Status: 400, Message: "itemId tidak valid."}
		}
		if r.Method == http.MethodPut {
			return g.gmUpsertVIPItem(ctx, w, r, actor, id)
		}
		if r.Method == http.MethodDelete {
			return g.gmDeleteVIPItem(ctx, w, actor, id)
		}

	case rest == "/redeem":
		if r.Method == http.MethodGet {
			if _, err := g.authGMAccount(ctx, r, gmLevelMod); err != nil {
				return err
			}
			return g.gmListRedeem(ctx, w)
		}
		if r.Method == http.MethodPost {
			actor, err := g.authGMAccount(ctx, r, gmLevelAdmin)
			if err != nil {
				return err
			}
			return g.gmUpsertRedeem(ctx, w, r, actor, "")
		}

	case strings.HasPrefix(rest, "/redeem/"):
		actor, err := g.authGMAccount(ctx, r, gmLevelAdmin)
		if err != nil {
			return err
		}
		code := strings.ToUpper(strings.TrimSpace(strings.TrimPrefix(rest, "/redeem/")))
		if code == "" {
			return &db.APIError{Status: 400, Message: "Kode tidak valid."}
		}
		if r.Method == http.MethodPut {
			return g.gmUpsertRedeem(ctx, w, r, actor, code)
		}
		if r.Method == http.MethodDelete {
			return g.gmDeleteRedeem(ctx, w, actor, code)
		}

	case rest == "/clans":
		if r.Method == http.MethodGet {
			if _, err := g.authGMAccount(ctx, r, gmLevelMod); err != nil {
				return err
			}
			return g.gmListClans(ctx, w, r)
		}

	case strings.HasPrefix(rest, "/clans/"):
		actor, err := g.authGMAccount(ctx, r, gmLevelAdmin)
		if err != nil {
			return err
		}
		cid, convErr := strconv.Atoi(strings.TrimPrefix(rest, "/clans/"))
		if convErr != nil || cid <= 0 {
			return &db.APIError{Status: 400, Message: "Clan ID tidak valid."}
		}
		if r.Method == http.MethodPut {
			return g.gmUpdateClan(ctx, w, r, actor, cid)
		}
		if r.Method == http.MethodDelete {
			return g.gmDeleteClan(ctx, w, actor, cid)
		}

	case rest == "/reports":
		if r.Method == http.MethodGet {
			if _, err := g.authGMAccount(ctx, r, gmLevelMod); err != nil {
				return err
			}
			return g.gmListReports(ctx, w, r)
		}

	case strings.HasPrefix(rest, "/reports/"):
		actor, err := g.authGMAccount(ctx, r, gmLevelMod)
		if err != nil {
			return err
		}
		rid, convErr := strconv.Atoi(strings.TrimPrefix(rest, "/reports/"))
		if convErr != nil || rid <= 0 {
			return &db.APIError{Status: 400, Message: "Report ID tidak valid."}
		}
		if r.Method == http.MethodPut {
			return g.gmUpdateReport(ctx, w, r, actor, rid)
		}
		if r.Method == http.MethodDelete {
			if actor.AccessLevel < gmLevelAdmin {
				return &db.APIError{Status: 403, Message: "Hapus laporan khusus Admin."}
			}
			return g.gmDeleteReport(ctx, w, actor, rid)
		}

	case r.Method == http.MethodGet && rest == "/audit":
		if _, err := g.authGMAccount(ctx, r, gmLevelMod); err != nil {
			return err
		}
		return g.gmListAudit(ctx, w, r)

	case r.Method == http.MethodGet && rest == "/anticheat":
		if _, err := g.authGMAccount(ctx, r, gmLevelMod); err != nil {
			return err
		}
		return g.gmListAnticheat(ctx, w)

	case r.Method == http.MethodPost && rest == "/device-bans":
		actor, err := g.authGMAccount(ctx, r, gmLevelMod)
		if err != nil {
			return err
		}
		return g.gmBanDeviceManual(ctx, w, r, actor)

	case strings.HasPrefix(rest, "/device-bans/"):
		actor, err := g.authGMAccount(ctx, r, gmLevelAdmin)
		if err != nil {
			return err
		}
		id, convErr := strconv.ParseInt(strings.TrimPrefix(rest, "/device-bans/"), 10, 64)
		if convErr != nil || id <= 0 {
			return &db.APIError{Status: 400, Message: "ID ban tidak valid."}
		}
		if r.Method == http.MethodDelete {
			return g.gmDeleteDeviceBan(ctx, w, actor, id)
		}
	}

	writeJSON(w, 404, map[string]string{"error": "endpoint GM tidak ditemukan"})
	return nil
}

func (g *Gateway) gmOverview(ctx context.Context, w http.ResponseWriter) error {
	var totalAccounts, totalClans, activeBans, openReports, shopItems int
	_ = g.db.Pool.QueryRow(ctx, `SELECT count(*) FROM accounts`).Scan(&totalAccounts)
	_ = g.db.Pool.QueryRow(ctx, `SELECT count(*) FROM system_clan`).Scan(&totalClans)
	_ = g.db.Pool.QueryRow(ctx, `SELECT count(DISTINCT player_id) FROM base_ban_history WHERE expire_date > now() AND type <> 'MUTE'`).Scan(&activeBans)
	_ = g.db.Pool.QueryRow(ctx, `SELECT count(*) FROM pb_community_reports WHERE status = 'open'`).Scan(&openReports)
	_ = g.db.Pool.QueryRow(ctx, `SELECT count(*) FROM system_shop WHERE item_visible = true`).Scan(&shopItems)

	var matches []LiveMatchDTO
	online := 0
	if g.liveMatchesFn != nil {
		matches, online = g.liveMatchesFn()
	}

	auditRows := []map[string]any{}
	if rows, err := g.db.Pool.Query(ctx, `
		SELECT id, actor_id, actor_nick, actor_level, action, target, detail, created_at
		  FROM pb_gm_audit_log
		 ORDER BY id DESC
		 LIMIT 12`); err == nil {
		defer rows.Close()
		for rows.Next() {
			var id, actorID int64
			var nick, action, target, detail string
			var lvl int
			var ts time.Time
			if rows.Scan(&id, &actorID, &nick, &lvl, &action, &target, &detail, &ts) == nil {
				auditRows = append(auditRows, map[string]any{
					"id": id, "actorId": actorID, "actorNick": nick, "actorLevel": lvl,
					"action": action, "target": target, "detail": detail,
					"createdAt": ts.Format(time.RFC3339),
				})
			}
		}
	}

	writeJSON(w, 200, map[string]any{
		"ok": true,
		"stats": map[string]any{
			"totalAccounts": totalAccounts,
			"onlinePlayers": online,
			"activeRooms":   len(matches),
			"totalClans":    totalClans,
			"activeBans":    activeBans,
			"openReports":   openReports,
			"shopItems":     shopItems,
		},
		"matches": matches,
		"audit":   auditRows,
	})
	return nil
}

func (g *Gateway) gmBroadcast(ctx context.Context, w http.ResponseWriter, r *http.Request, actor *gmActor) error {
	var body struct {
		Message string `json:"message"`
	}
	if err := readGMJSON(r, &body); err != nil {
		return err
	}
	msg := strings.TrimSpace(body.Message)
	if msg == "" || len(msg) > 220 {
		return &db.APIError{Status: 400, Message: "Pesan broadcast wajib 1–220 karakter."}
	}
	sent := 0
	if g.gmHooks.Broadcast != nil {
		sent = g.gmHooks.Broadcast("[GM] " + msg)
	}
	g.writeGMAudit(ctx, actor, "server.broadcast", "all", msg)
	writeJSON(w, 200, map[string]any{
		"ok":      true,
		"sent":    sent,
		"message": fmt.Sprintf("Broadcast terkirim ke %d pemain online.", sent),
	})
	return nil
}

func (g *Gateway) gmListPlayers(ctx context.Context, w http.ResponseWriter, r *http.Request) error {
	q := strings.TrimSpace(r.URL.Query().Get("q"))
	role := strings.TrimSpace(r.URL.Query().Get("role"))
	status := strings.TrimSpace(r.URL.Query().Get("status"))
	page, _ := strconv.Atoi(r.URL.Query().Get("page"))
	if page < 1 {
		page = 1
	}
	limit, _ := strconv.Atoi(r.URL.Query().Get("limit"))
	if limit < 1 || limit > 100 {
		limit = 25
	}
	offset := (page - 1) * limit

	onlineSet := map[int64]bool{}
	if g.gmHooks.OnlinePlayers != nil {
		onlineSet = g.gmHooks.OnlinePlayers()
	}

	conds := []string{"1=1"}
	args := []any{}
	argIdx := 1
	if q != "" {
		conds = append(conds, fmt.Sprintf("(CAST(a.player_id AS text) = $%d OR LOWER(a.username) LIKE $%d OR LOWER(a.nickname) LIKE $%d)", argIdx, argIdx+1, argIdx+1))
		args = append(args, q, "%"+strings.ToLower(q)+"%")
		argIdx += 2
	}
	switch role {
	case "normal":
		conds = append(conds, "COALESCE(a.access_level,0) = 0")
	case "mod":
		conds = append(conds, "COALESCE(a.access_level,0) >= 50 AND COALESCE(a.access_level,0) < 100")
	case "gm", "admin":
		conds = append(conds, "COALESCE(a.access_level,0) >= 100")
	case "staff":
		conds = append(conds, "COALESCE(a.access_level,0) >= 50")
	}
	if status == "banned" {
		conds = append(conds, "EXISTS (SELECT 1 FROM base_ban_history b WHERE (b.owner_id=a.player_id OR b.player_id=a.player_id) AND b.expire_date > now() AND b.type <> 'MUTE')")
	} else if status == "online" {
		ids := make([]int64, 0, len(onlineSet))
		for id := range onlineSet {
			ids = append(ids, id)
		}
		if len(ids) == 0 {
			writeJSON(w, 200, map[string]any{"ok": true, "total": 0, "page": page, "players": []any{}})
			return nil
		}
		conds = append(conds, fmt.Sprintf("(a.online = true OR a.player_id = ANY($%d))", argIdx))
		args = append(args, ids)
		argIdx++
	}

	where := strings.Join(conds, " AND ")
	var total int
	if err := g.db.Pool.QueryRow(ctx, "SELECT count(*) FROM accounts a WHERE "+where, args...).Scan(&total); err != nil {
		return err
	}

	queryArgs := append(append([]any{}, args...), limit, offset)
	rows, err := g.db.Pool.Query(ctx, fmt.Sprintf(`
		SELECT a.player_id, COALESCE(a.username,''), COALESCE(a.nickname,''), COALESCE(a.rank,0),
		       COALESCE(a.experience,0), COALESCE(a.gold,0), COALESCE(a.cash,0),
		       COALESCE(a.pc_cafe,0), COALESCE(a.access_level,0), COALESCE(a.online,false),
		       COALESCE(a.clan_id,0), COALESCE(c.name,''),
		       COALESCE((SELECT MAX(b.expire_date) FROM base_ban_history b WHERE (b.owner_id=a.player_id OR b.player_id=a.player_id) AND b.expire_date > now() AND b.type <> 'MUTE'), '1970-01-01'::timestamp) AS ban_until
		  FROM accounts a
		  LEFT JOIN system_clan c ON c.id = a.clan_id
		 WHERE %s
		 ORDER BY a.access_level DESC, a.player_id ASC
		 LIMIT $%d OFFSET $%d`, where, argIdx, argIdx+1), queryArgs...)
	if err != nil {
		return err
	}
	defer rows.Close()

	players := []map[string]any{}
	for rows.Next() {
		var pid int64
		var uname, nick, clanName string
		var rank, exp, gold, cash, vip, accLvl, clanID int
		var dbOnline bool
		var banUntil time.Time
		if rows.Scan(&pid, &uname, &nick, &rank, &exp, &gold, &cash, &vip, &accLvl, &dbOnline, &clanID, &clanName, &banUntil) == nil {
			banned := banUntil.Year() > 1975
			players = append(players, map[string]any{
				"playerId":    pid,
				"username":    uname,
				"nickname":    nick,
				"rank":        rank,
				"experience":  exp,
				"gold":        gold,
				"cash":        cash,
				"vipTier":     vip,
				"accessLevel": accLvl,
				"roleName":    gmRoleName(accLvl),
				"online":      onlineSet[pid] || dbOnline,
				"clanId":      clanID,
				"clanName":    clanName,
				"banned":      banned,
				"banUntil":    banUntil.Format(time.RFC3339),
			})
		}
	}

	writeJSON(w, 200, map[string]any{
		"ok":      true,
		"total":   total,
		"page":    page,
		"limit":   limit,
		"players": players,
	})
	return nil
}

func (g *Gateway) gmCreatePlayer(ctx context.Context, w http.ResponseWriter, r *http.Request, actor *gmActor) error {
	var body struct {
		Username    string `json:"username"`
		Password    string `json:"password"`
		Nickname    string `json:"nickname"`
		AccessLevel int    `json:"accessLevel"`
		Rank        int    `json:"rank"`
		Gold        int    `json:"gold"`
		Cash        int    `json:"cash"`
		VipTier     int    `json:"vipTier"`
	}
	if err := readGMJSON(r, &body); err != nil {
		return err
	}
	uname := strings.TrimSpace(body.Username)
	nick := strings.TrimSpace(body.Nickname)
	if nick == "" {
		nick = uname
	}
	if len(uname) < 3 || len(uname) > 16 || len(body.Password) < 6 {
		return &db.APIError{Status: 400, Message: "Username 3–16 karakter & password min. 6 karakter."}
	}
	pwHash, err := db.HashPassword(body.Password)
	if err != nil {
		return err
	}
	tx, err := g.db.Pool.Begin(ctx)
	if err != nil {
		return err
	}
	defer func() { _ = tx.Rollback(ctx) }()

	var exists int
	if tx.QueryRow(ctx, `SELECT 1 FROM accounts WHERE username=$1`, uname).Scan(&exists) == nil {
		return &db.APIError{Status: 409, Message: "Username sudah terdaftar."}
	}
	if _, err := tx.Exec(ctx, `INSERT INTO account_api_credentials (username, password_hash) VALUES ($1, $2) ON CONFLICT (username) DO UPDATE SET password_hash=$2, updated_at=now()`, uname, pwHash); err != nil {
		return err
	}
	gold := body.Gold
	if gold < 0 {
		gold = 25000
	}
	cash := body.Cash
	if cash < 0 {
		cash = 5000
	}
	var pid int64
	if err := tx.QueryRow(ctx, `
		INSERT INTO accounts (username, password, nickname, email, token, rank, gold, cash, pc_cafe, access_level)
		VALUES ($1, $2, $3, $4, '', $5, $6, $7, $8, $9)
		RETURNING player_id`,
		uname, db.GenerateToken()[:12], nick, uname+"@webclient.local", body.Rank, gold, cash, body.VipTier, body.AccessLevel).Scan(&pid); err != nil {
		return err
	}
	if err := tx.Commit(ctx); err != nil {
		return err
	}
	if body.VipTier > 0 {
		shared.UpsertPlayerVIP(ctx, g.db.Pool, pid, cafeBenefitName(body.VipTier), shared.PermanentVIPExpirate)
	}
	g.writeGMAudit(ctx, actor, "player.create", fmt.Sprintf("%d:%s", pid, uname), fmt.Sprintf("role=%d rank=%d", body.AccessLevel, body.Rank))
	writeJSON(w, 201, map[string]any{
		"ok":       true,
		"playerId": pid,
		"message":  fmt.Sprintf("Akun %s (ID %d) berhasil dibuat.", nick, pid),
	})
	return nil
}

func (g *Gateway) gmRoutePlayerSub(ctx context.Context, w http.ResponseWriter, r *http.Request, tail string) error {
	parts := strings.Split(tail, "/")
	pid, err := strconv.ParseInt(parts[0], 10, 64)
	if err != nil || pid <= 0 {
		return &db.APIError{Status: 400, Message: "Player ID tidak valid."}
	}

	if len(parts) == 1 {
		switch r.Method {
		case http.MethodGet:
			if _, err := g.authGMAccount(ctx, r, gmLevelMod); err != nil {
				return err
			}
			return g.gmGetPlayerDetail(ctx, w, pid)
		case http.MethodPut:
			actor, err := g.authGMAccount(ctx, r, gmLevelAdmin)
			if err != nil {
				return err
			}
			return g.gmUpdatePlayer(ctx, w, r, actor, pid)
		case http.MethodDelete:
			actor, err := g.authGMAccount(ctx, r, gmLevelAdmin)
			if err != nil {
				return err
			}
			return g.gmDeletePlayer(ctx, w, actor, pid)
		}
	}

	if len(parts) == 2 {
		switch parts[1] {
		case "kick":
			if r.Method == http.MethodPost {
				actor, err := g.authGMAccount(ctx, r, gmLevelMod)
				if err != nil {
					return err
				}
				return g.gmKickPlayer(ctx, w, actor, pid)
			}
		case "ban":
			if r.Method == http.MethodPost {
				actor, err := g.authGMAccount(ctx, r, gmLevelMod)
				if err != nil {
					return err
				}
				return g.gmBanPlayer(ctx, w, r, actor, pid)
			}
		case "unban":
			if r.Method == http.MethodPost {
				actor, err := g.authGMAccount(ctx, r, gmLevelMod)
				if err != nil {
					return err
				}
				return g.gmUnbanPlayer(ctx, w, actor, pid)
			}
		case "mute":
			if r.Method == http.MethodPost {
				actor, err := g.authGMAccount(ctx, r, gmLevelMod)
				if err != nil {
					return err
				}
				return g.gmMutePlayer(ctx, w, r, actor, pid)
			}
		case "items":
			if r.Method == http.MethodPost {
				actor, err := g.authGMAccount(ctx, r, gmLevelAdmin)
				if err != nil {
					return err
				}
				return g.gmGrantPlayerItem(ctx, w, r, actor, pid)
			}
		}
	}

	if len(parts) == 3 && parts[1] == "items" {
		oid, convErr := strconv.ParseInt(parts[2], 10, 64)
		if convErr != nil || oid <= 0 {
			return &db.APIError{Status: 400, Message: "Object ID item tidak valid."}
		}
		actor, err := g.authGMAccount(ctx, r, gmLevelAdmin)
		if err != nil {
			return err
		}
		if r.Method == http.MethodPut {
			return g.gmUpdatePlayerItem(ctx, w, r, actor, pid, oid)
		}
		if r.Method == http.MethodDelete {
			return g.gmDeletePlayerItem(ctx, w, actor, pid, oid)
		}
	}

	writeJSON(w, 404, map[string]string{"error": "endpoint player GM tidak ditemukan"})
	return nil
}

func (g *Gateway) gmGetPlayerDetail(ctx context.Context, w http.ResponseWriter, pid int64) error {
	var uname, nick, clanName, email string
	var rank, exp, gold, cash, vip, accLvl, clanID, rib, ens, med, mas int
	var dbOnline bool
	err := g.db.Pool.QueryRow(ctx, `
		SELECT COALESCE(a.username,''), COALESCE(a.nickname,''), COALESCE(a.email,''),
		       COALESCE(a.rank,0), COALESCE(a.experience,0), COALESCE(a.gold,0), COALESCE(a.cash,0),
		       COALESCE(a.pc_cafe,0), COALESCE(a.access_level,0), COALESCE(a.online,false),
		       COALESCE(a.clan_id,0), COALESCE(c.name,''),
		       COALESCE(a.ribbon,0), COALESCE(a.ensign,0), COALESCE(a.medal,0), COALESCE(a.master_medal,0)
		  FROM accounts a
		  LEFT JOIN system_clan c ON c.id = a.clan_id
		 WHERE a.player_id = $1`, pid).
		Scan(&uname, &nick, &email, &rank, &exp, &gold, &cash, &vip, &accLvl, &dbOnline, &clanID, &clanName, &rib, &ens, &med, &mas)
	if err != nil {
		return &db.APIError{Status: 404, Message: "Pemain tidak ditemukan."}
	}
	var titleFlags int64
	titleSlots := 1
	_ = g.db.Pool.QueryRow(ctx, `SELECT COALESCE(flags,0), COALESCE(slots,1) FROM player_titles WHERE owner_id = $1`, pid).Scan(&titleFlags, &titleSlots)

	var banReason string
	var banExpire time.Time
	banned := g.db.Pool.QueryRow(ctx, `
		SELECT COALESCE(reason,''), expire_date
		  FROM base_ban_history
		 WHERE (owner_id=$1 OR player_id=$1) AND expire_date > now() AND type <> 'MUTE'
		 ORDER BY object_id DESC LIMIT 1`, pid).Scan(&banReason, &banExpire) == nil

	var muteExpire time.Time
	muted := g.db.Pool.QueryRow(ctx, `
		SELECT expire_date
		  FROM base_ban_history
		 WHERE (owner_id=$1 OR player_id=$1) AND expire_date > now() AND type = 'MUTE'
		 ORDER BY object_id DESC LIMIT 1`, pid).Scan(&muteExpire) == nil

	onlineSet := map[int64]bool{}
	if g.gmHooks.OnlinePlayers != nil {
		onlineSet = g.gmHooks.OnlinePlayers()
	}

	items := []map[string]any{}
	if rows, qErr := g.db.Pool.Query(ctx, `
		SELECT object_id, id, COALESCE(name,''), count, equip
		  FROM player_items
		 WHERE owner_id = $1
		 ORDER BY object_id DESC
		 LIMIT 300`, pid); qErr == nil {
		defer rows.Close()
		for rows.Next() {
			var oid, cnt int64
			var id, eq int
			var nm string
			if rows.Scan(&oid, &id, &nm, &cnt, &eq) == nil {
				items = append(items, map[string]any{
					"objectId": oid, "itemId": id, "name": nm, "count": cnt, "equip": eq,
				})
			}
		}
	}

	devices, _ := g.db.PlayerDevices(ctx, pid)

	writeJSON(w, 200, map[string]any{
		"ok": true,
		"player": map[string]any{
			"playerId":       pid,
			"username":       uname,
			"nickname":       nick,
			"email":          email,
			"rank":           rank,
			"experience":     exp,
			"gold":           gold,
			"cash":           cash,
			"vipTier":        vip,
			"accessLevel":    accLvl,
			"roleName":       gmRoleName(accLvl),
			"online":         onlineSet[pid] || dbOnline,
			"clanId":         clanID,
			"clanName":       clanName,
			"ribbon":         rib,
			"ensign":         ens,
			"medal":          med,
			"master":         mas,
			"titleSlots":     titleSlots,
			"unlockedTitles": countUnlockedTitles(titleFlags),
			"banned":         banned,
			"banReason":      banReason,
			"banUntil":       banExpire.Format(time.RFC3339),
			"muted":          muted,
			"muteUntil":      muteExpire.Format(time.RFC3339),
		},
		"items":   items,
		"devices": devices,
	})
	return nil
}

func (g *Gateway) gmUpdatePlayer(ctx context.Context, w http.ResponseWriter, r *http.Request, actor *gmActor, pid int64) error {
	var body struct {
		Nickname        string  `json:"nickname"`
		Rank            int     `json:"rank"`
		Experience      int     `json:"experience"`
		Gold            int     `json:"gold"`
		Cash            int     `json:"cash"`
		VipTier         int     `json:"vipTier"`
		AccessLevel     int     `json:"accessLevel"`
		Ribbon          int     `json:"ribbon"`
		Ensign          int     `json:"ensign"`
		Medal           int     `json:"medal"`
		Master          int     `json:"master"`
		UnlockAllTitles bool    `json:"unlockAllTitles"`
		NewPassword     *string `json:"newPassword"`
	}
	if err := readGMJSON(r, &body); err != nil {
		return err
	}
	if body.Rank < 0 || body.Rank > 59 {
		return &db.APIError{Status: 400, Message: "Rank harus antara 0–59."}
	}
	if body.AccessLevel != 0 && body.AccessLevel != 50 && body.AccessLevel != 100 {
		return &db.APIError{Status: 400, Message: "Role access_level harus 0 (Normal), 50 (Moderator), atau 100 (Admin/GM)."}
	}
	if pid == actor.PlayerID && body.AccessLevel < gmLevelAdmin {
		return &db.APIError{Status: 400, Message: "Kamu tidak dapat menurunkan role Admin milikmu sendiri dari panel."}
	}
	nick := strings.TrimSpace(body.Nickname)
	if nick == "" {
		return &db.APIError{Status: 400, Message: "Nickname tidak boleh kosong."}
	}

	var uname string
	err := g.db.Pool.QueryRow(ctx, `
		UPDATE accounts
		   SET nickname = $2, rank = $3, experience = $4, gold = $5, cash = $6,
		       pc_cafe = $7, access_level = $8, ribbon = $9, ensign = $10, medal = $11, master_medal = $12
		 WHERE player_id = $1
		 RETURNING COALESCE(username,'')`,
		pid, nick, body.Rank, body.Experience, body.Gold, body.Cash,
		body.VipTier, body.AccessLevel, body.Ribbon, body.Ensign, body.Medal, body.Master).Scan(&uname)
	if err != nil {
		return &db.APIError{Status: 404, Message: "Akun tidak ditemukan."}
	}
	if body.VipTier > 0 {
		shared.UpsertPlayerVIP(ctx, g.db.Pool, pid, cafeBenefitName(body.VipTier), shared.PermanentVIPExpirate)
	} else {
		shared.DeletePlayerVIP(ctx, g.db.Pool, pid)
	}

	if body.NewPassword != nil && strings.TrimSpace(*body.NewPassword) != "" {
		pw := strings.TrimSpace(*body.NewPassword)
		if len(pw) < 6 {
			return &db.APIError{Status: 400, Message: "Password baru minimal 6 karakter."}
		}
		if pwHash, hErr := db.HashPassword(pw); hErr == nil && uname != "" {
			_, _ = g.db.Pool.Exec(ctx, `
				INSERT INTO account_api_credentials (username, password_hash)
				VALUES ($1, $2)
				ON CONFLICT (username) DO UPDATE SET password_hash=$2, updated_at=now()`, uname, pwHash)
		}
	}

	var titleFlagsPtr *uint64
	var titleSlotsPtr *int
	if body.UnlockAllTitles {
		allFlags := (uint64(1) << 45) - 2
		slots := 3
		_, _ = g.db.Pool.Exec(ctx, `
			INSERT INTO player_titles (owner_id, flags, slots)
			VALUES ($1, $2, 3)
			ON CONFLICT (owner_id) DO UPDATE SET flags = (player_titles.flags | $2), slots = GREATEST(player_titles.slots, 3)`,
			pid, int64(allFlags))
		titleFlagsPtr = &allFlags
		titleSlotsPtr = &slots
	}

	if g.gmHooks.SyncAccount != nil {
		g.gmHooks.SyncAccount(pid, &body.Rank, &body.Experience, &body.AccessLevel, &nick)
	}
	if g.onWalletSync != nil {
		vt := body.VipTier
		g.onWalletSync(pid, body.Gold, body.Cash, &vt)
	}
	if g.onProfileSync != nil {
		g.onProfileSync(pid, body.Gold, body.Cash, body.Ribbon, body.Ensign, body.Medal, body.Master, titleFlagsPtr, titleSlotsPtr)
	}

	g.writeGMAudit(ctx, actor, "player.update", fmt.Sprintf("%d:%s", pid, nick),
		fmt.Sprintf("role=%d rank=%d exp=%d gold=%d cash=%d vip=%d", body.AccessLevel, body.Rank, body.Experience, body.Gold, body.Cash, body.VipTier))

	writeJSON(w, 200, map[string]any{
		"ok":      true,
		"message": fmt.Sprintf("Data akun %s (ID %d) berhasil diperbarui.", nick, pid),
	})
	return nil
}

func (g *Gateway) gmDeletePlayer(ctx context.Context, w http.ResponseWriter, actor *gmActor, pid int64) error {
	if pid == actor.PlayerID {
		return &db.APIError{Status: 400, Message: "Tidak dapat menghapus akun sendiri."}
	}
	var uname, nick string
	var lvl int
	if err := g.db.Pool.QueryRow(ctx, `SELECT COALESCE(username,''), COALESCE(nickname,''), COALESCE(access_level,0) FROM accounts WHERE player_id=$1`, pid).Scan(&uname, &nick, &lvl); err != nil {
		return &db.APIError{Status: 404, Message: "Pemain tidak ditemukan."}
	}
	if lvl >= gmLevelAdmin {
		return &db.APIError{Status: 403, Message: "Turunkan role Admin menjadi Normal dulu sebelum menghapus akun."}
	}
	if g.kickGame != nil {
		g.kickGame(pid)
	}
	_, _ = g.db.Pool.Exec(ctx, `DELETE FROM player_items WHERE owner_id=$1`, pid)
	_, _ = g.db.Pool.Exec(ctx, `DELETE FROM player_characters WHERE owner_id=$1`, pid)
	_, _ = g.db.Pool.Exec(ctx, `DELETE FROM player_titles WHERE owner_id=$1`, pid)
	_, _ = g.db.Pool.Exec(ctx, `DELETE FROM player_equipments WHERE owner_id=$1`, pid)
	_, _ = g.db.Pool.Exec(ctx, `DELETE FROM player_configs WHERE owner_id=$1`, pid)
	_, _ = g.db.Pool.Exec(ctx, `DELETE FROM pb_private_claims WHERE player_id=$1`, pid)
	_, _ = g.db.Pool.Exec(ctx, `DELETE FROM auth_tokens WHERE player_id=$1`, pid)
	_, _ = g.db.Pool.Exec(ctx, `DELETE FROM anticheat_detections WHERE player_id=$1`, pid)
	_, _ = g.db.Pool.Exec(ctx, `DELETE FROM accounts WHERE player_id=$1`, pid)
	if uname != "" {
		_, _ = g.db.Pool.Exec(ctx, `DELETE FROM account_api_credentials WHERE username=$1`, uname)
	}
	g.writeGMAudit(ctx, actor, "player.delete", fmt.Sprintf("%d:%s", pid, nick), "username="+uname)
	writeJSON(w, 200, map[string]any{"ok": true, "message": fmt.Sprintf("Akun %s (ID %d) dihapus.", nick, pid)})
	return nil
}

func (g *Gateway) gmGrantPlayerItem(ctx context.Context, w http.ResponseWriter, r *http.Request, actor *gmActor, pid int64) error {
	var body struct {
		ItemID int    `json:"itemId"`
		Name   string `json:"name"`
		Equip  int    `json:"equip"`
		Days   int    `json:"days"`
		Count  int64  `json:"count"`
	}
	if err := readGMJSON(r, &body); err != nil {
		return err
	}
	if body.ItemID <= 0 {
		return &db.APIError{Status: 400, Message: "Item ID wajib diisi (> 0)."}
	}
	name := strings.TrimSpace(body.Name)
	if name == "" {
		_ = g.db.Pool.QueryRow(ctx, `SELECT COALESCE(item_name,'') FROM system_shop WHERE item_id=$1 LIMIT 1`, body.ItemID).Scan(&name)
		if name == "" {
			name = fmt.Sprintf("Item #%d", body.ItemID)
		}
	}
	equip := body.Equip
	if equip != shared.ItemEquipPermanent {
		equip = shared.ItemEquipDurable
	}
	var count uint32
	if equip == shared.ItemEquipPermanent {
		count = 1
	} else if body.Count > 0 {
		count = uint32(body.Count)
	} else {
		days := body.Days
		if days < 1 {
			days = 7
		}
		count = uint32(days * 86400)
	}

	handled := false
	ok := false
	if g.gmHooks.GrantItem != nil {
		handled, ok = g.gmHooks.GrantItem(pid, body.ItemID, name, equip, count)
	}
	if handled {
		if !ok {
			return &db.APIError{Status: 500, Message: "Gagal memberikan item ke player online."}
		}
	} else {
		var oid int64
		var exEq int
		var exCnt int64
		err := g.db.Pool.QueryRow(ctx, `SELECT object_id, equip, count FROM player_items WHERE owner_id=$1 AND id=$2 LIMIT 1`, pid, body.ItemID).Scan(&oid, &exEq, &exCnt)
		if errors.Is(err, pgx.ErrNoRows) {
			_, err = g.db.Pool.Exec(ctx, `INSERT INTO player_items(owner_id, id, name, count, equip) VALUES($1, $2, $3, $4, $5)`, pid, body.ItemID, name, int64(count), equip)
			if err != nil {
				return err
			}
		} else if err == nil {
			if equip == shared.ItemEquipPermanent {
				_, err = g.db.Pool.Exec(ctx, `UPDATE player_items SET equip=3, count=1 WHERE object_id=$1`, oid)
			} else if exEq == shared.ItemEquipDurable {
				_, err = g.db.Pool.Exec(ctx, `UPDATE player_items SET count=count+$1 WHERE object_id=$2`, int64(count), oid)
			} else if exEq == shared.ItemEquipTemporary {
				now := g.cfg.Now()
				exact := shared.ConvertDate(strconv.FormatInt(exCnt, 10), now.Location())
				if exact.Before(now) {
					exact = now
				}
				next := shared.NowNum(exact.Add(time.Duration(count)*time.Second), "yyMMddHHmm")
				_, err = g.db.Pool.Exec(ctx, `UPDATE player_items SET count=$1 WHERE object_id=$2`, int64(next), oid)
			}
			if err != nil {
				return err
			}
		} else {
			return err
		}
	}

	g.writeGMAudit(ctx, actor, "player.grant_item", fmt.Sprintf("pid=%d", pid), fmt.Sprintf("item=%d (%s) equip=%d count=%d", body.ItemID, name, equip, count))
	writeJSON(w, 200, map[string]any{
		"ok":      true,
		"message": fmt.Sprintf("%s berhasil dikirim ke inventori pemain!", name),
	})
	return nil
}

func (g *Gateway) gmUpdatePlayerItem(ctx context.Context, w http.ResponseWriter, r *http.Request, actor *gmActor, pid, oid int64) error {
	var body struct {
		Equip int   `json:"equip"`
		Count int64 `json:"count"`
	}
	if err := readGMJSON(r, &body); err != nil {
		return err
	}
	if body.Equip < 1 || body.Equip > 3 {
		return &db.APIError{Status: 400, Message: "Equip harus 1 (Durable), 2 (Temporary), atau 3 (Permanent)."}
	}
	tag, err := g.db.Pool.Exec(ctx, `UPDATE player_items SET equip=$1, count=$2 WHERE owner_id=$3 AND object_id=$4`, body.Equip, body.Count, pid, oid)
	if err != nil || tag.RowsAffected() == 0 {
		return &db.APIError{Status: 404, Message: "Item tidak ditemukan di inventori."}
	}
	g.writeGMAudit(ctx, actor, "player.update_item", fmt.Sprintf("pid=%d oid=%d", pid, oid), fmt.Sprintf("equip=%d count=%d", body.Equip, body.Count))
	writeJSON(w, 200, map[string]any{"ok": true, "message": "Item inventori berhasil diperbarui."})
	return nil
}

func (g *Gateway) gmDeletePlayerItem(ctx context.Context, w http.ResponseWriter, actor *gmActor, pid, oid int64) error {
	tag, err := g.db.Pool.Exec(ctx, `DELETE FROM player_items WHERE owner_id=$1 AND object_id=$2`, pid, oid)
	if err != nil || tag.RowsAffected() == 0 {
		return &db.APIError{Status: 404, Message: "Item tidak ditemukan."}
	}
	if g.gmHooks.RemoveItem != nil {
		g.gmHooks.RemoveItem(pid, oid)
	}
	g.writeGMAudit(ctx, actor, "player.delete_item", fmt.Sprintf("pid=%d oid=%d", pid, oid), "")
	writeJSON(w, 200, map[string]any{"ok": true, "message": "Item dihapus dari inventori pemain."})
	return nil
}

func (g *Gateway) gmKickPlayer(ctx context.Context, w http.ResponseWriter, actor *gmActor, pid int64) error {
	var targetLvl int
	var nick string
	if err := g.db.Pool.QueryRow(ctx, `SELECT COALESCE(nickname,''), COALESCE(access_level,0) FROM accounts WHERE player_id=$1`, pid).Scan(&nick, &targetLvl); err != nil {
		return &db.APIError{Status: 404, Message: "Pemain tidak ditemukan."}
	}
	if targetLvl >= actor.AccessLevel && pid != actor.PlayerID {
		return &db.APIError{Status: 403, Message: "Tidak bisa kick staf dengan level setara atau lebih tinggi."}
	}
	kicked := false
	if g.kickGame != nil {
		kicked = g.kickGame(pid)
	}
	g.writeGMAudit(ctx, actor, "player.kick", fmt.Sprintf("%d:%s", pid, nick), fmt.Sprintf("online=%v", kicked))
	writeJSON(w, 200, map[string]any{
		"ok":      true,
		"kicked":  kicked,
		"message": fmt.Sprintf("Kick dikirim ke %s.", nick),
	})
	return nil
}

func (g *Gateway) gmBanPlayer(ctx context.Context, w http.ResponseWriter, r *http.Request, actor *gmActor, pid int64) error {
	var body struct {
		Days      int    `json:"days"`
		Reason    string `json:"reason"`
		BanDevice bool   `json:"banDevice"`
	}
	if err := readGMJSON(r, &body); err != nil {
		return err
	}
	var targetLvl int
	var nick string
	if err := g.db.Pool.QueryRow(ctx, `SELECT COALESCE(nickname,''), COALESCE(access_level,0) FROM accounts WHERE player_id=$1`, pid).Scan(&nick, &targetLvl); err != nil {
		return &db.APIError{Status: 404, Message: "Pemain tidak ditemukan."}
	}
	if pid == actor.PlayerID || targetLvl >= actor.AccessLevel {
		return &db.APIError{Status: 403, Message: "Tidak dapat mem-ban akun sendiri atau staf dengan level setara/lebih tinggi."}
	}
	now := time.Now().UTC()
	dur := 36500 * 24 * time.Hour
	banType := "PERMANENT"
	if body.Days > 0 {
		dur = time.Duration(body.Days) * 24 * time.Hour
		banType = "NORMAL"
	}
	reason := strings.TrimSpace(body.Reason)
	if reason == "" {
		reason = "GM Panel Action"
	}
	var oid int64
	err := g.db.Pool.QueryRow(ctx, `
		INSERT INTO base_ban_history(owner_id, player_id, type, value, reason, start_date, expire_date)
		VALUES($1, $1, $2, $3, $4, $5, $6)
		RETURNING object_id`,
		pid, banType, strconv.FormatInt(pid, 10), reason, now, now.Add(dur)).Scan(&oid)
	if err != nil {
		return err
	}
	_, _ = g.db.Pool.Exec(ctx, `UPDATE accounts SET ban_object_id=$1 WHERE player_id=$2`, oid, pid)
	bannedDevices := 0
	if body.BanDevice {
		bannedDevices, _ = g.db.BanDevice(ctx, pid, "", reason, actor.Nickname, body.Days)
	}
	if g.kickGame != nil {
		g.kickGame(pid)
	}
	g.writeGMAudit(ctx, actor, "player.ban", fmt.Sprintf("%d:%s", pid, nick), fmt.Sprintf("type=%s days=%d device=%v(%d) reason=%s", banType, body.Days, body.BanDevice, bannedDevices, reason))
	msg := fmt.Sprintf("%s telah di-ban (%s).", nick, banType)
	if body.BanDevice {
		msg = fmt.Sprintf("%s telah di-ban (%s) + %d device diblokir.", nick, banType, bannedDevices)
	}
	writeJSON(w, 200, map[string]any{"ok": true, "bannedDevices": bannedDevices, "message": msg})
	return nil
}

func (g *Gateway) gmUnbanPlayer(ctx context.Context, w http.ResponseWriter, actor *gmActor, pid int64) error {
	now := time.Now().UTC()
	_, _ = g.db.Pool.Exec(ctx, `UPDATE base_ban_history SET expire_date=$2 WHERE (owner_id=$1 OR player_id=$1) AND expire_date > $2 AND type <> 'MUTE'`, pid, now)
	_, _ = g.db.Pool.Exec(ctx, `UPDATE accounts SET ban_object_id=0 WHERE player_id=$1`, pid)
	_ = g.db.UnbanPlayerDevices(ctx, pid)
	g.writeGMAudit(ctx, actor, "player.unban", fmt.Sprintf("pid=%d", pid), "")
	writeJSON(w, 200, map[string]any{"ok": true, "message": "Status ban akun & device pemain berhasil dicabut."})
	return nil
}

func (g *Gateway) gmMutePlayer(ctx context.Context, w http.ResponseWriter, r *http.Request, actor *gmActor, pid int64) error {
	var body struct {
		Minutes int    `json:"minutes"`
		Reason  string `json:"reason"`
	}
	if err := readGMJSON(r, &body); err != nil {
		return err
	}
	now := time.Now().UTC()
	if body.Minutes <= 0 {
		_, _ = g.db.Pool.Exec(ctx, `UPDATE base_ban_history SET expire_date=$2 WHERE (owner_id=$1 OR player_id=$1) AND type='MUTE' AND expire_date > $2`, pid, now)
		g.writeGMAudit(ctx, actor, "player.unmute", fmt.Sprintf("pid=%d", pid), "")
		writeJSON(w, 200, map[string]any{"ok": true, "message": "Mute chat pemain dicabut."})
		return nil
	}
	reason := strings.TrimSpace(body.Reason)
	if reason == "" {
		reason = "GM Chat Mute"
	}
	_, err := g.db.Pool.Exec(ctx, `
		INSERT INTO base_ban_history(owner_id, player_id, type, value, reason, start_date, expire_date)
		VALUES($1, $1, 'MUTE', $2, $3, $4, $5)`,
		pid, strconv.FormatInt(pid, 10), reason, now, now.Add(time.Duration(body.Minutes)*time.Minute))
	if err != nil {
		return err
	}
	g.writeGMAudit(ctx, actor, "player.mute", fmt.Sprintf("pid=%d", pid), fmt.Sprintf("minutes=%d", body.Minutes))
	writeJSON(w, 200, map[string]any{"ok": true, "message": fmt.Sprintf("Pemain di-mute selama %d menit.", body.Minutes)})
	return nil
}

func (g *Gateway) gmListShop(ctx context.Context, w http.ResponseWriter, r *http.Request) error {
	q := strings.TrimSpace(r.URL.Query().Get("q"))
	vis := strings.TrimSpace(r.URL.Query().Get("visible"))
	page, _ := strconv.Atoi(r.URL.Query().Get("page"))
	if page < 1 {
		page = 1
	}
	limit, _ := strconv.Atoi(r.URL.Query().Get("limit"))
	if limit < 1 || limit > 100 {
		limit = 30
	}
	offset := (page - 1) * limit

	conds := []string{"1=1"}
	args := []any{}
	idx := 1
	if q != "" {
		conds = append(conds, fmt.Sprintf("(CAST(item_id AS text) = $%d OR LOWER(item_name) LIKE $%d)", idx, idx+1))
		args = append(args, q, "%"+strings.ToLower(q)+"%")
		idx += 2
	}
	if vis == "true" {
		conds = append(conds, "item_visible = true")
	} else if vis == "false" {
		conds = append(conds, "item_visible = false")
	}
	where := strings.Join(conds, " AND ")
	var total int
	if err := g.db.Pool.QueryRow(ctx, "SELECT count(*) FROM system_shop WHERE "+where, args...).Scan(&total); err != nil {
		return err
	}
	qArgs := append(append([]any{}, args...), limit, offset)
	rows, err := g.db.Pool.Query(ctx, fmt.Sprintf(`
		SELECT item_id, item_name, item_consume, "Item_count_list", price_cash_list, price_gold_list,
		       title_requi, shop_tag, item_visible, discount_percent, sale_type
		  FROM system_shop
		 WHERE %s
		 ORDER BY item_visible DESC, item_id ASC
		 LIMIT $%d OFFSET $%d`, where, idx, idx+1), qArgs...)
	if err != nil {
		return err
	}
	defer rows.Close()

	items := []map[string]any{}
	for rows.Next() {
		var id, consume, titleReq, tag, disc, saleType int
		var name, countList, cashList, goldList string
		var visible bool
		if rows.Scan(&id, &name, &consume, &countList, &cashList, &goldList, &titleReq, &tag, &visible, &disc, &saleType) == nil {
			items = append(items, map[string]any{
				"source":          "shop",
				"itemId":          id,
				"itemName":        name,
				"itemConsume":     consume,
				"itemCountList":   countList,
				"priceCashList":   cashList,
				"priceGoldList":   goldList,
				"titleRequi":      titleReq,
				"shopTag":         tag,
				"itemVisible":     visible,
				"discountPercent": disc,
				"saleType":        saleType,
			})
		}
	}
	writeJSON(w, 200, map[string]any{"ok": true, "total": total, "page": page, "limit": limit, "items": items})
	return nil
}

func normalizeShopSource(raw string) string {
	if strings.EqualFold(strings.TrimSpace(raw), "effect") {
		return "effect"
	}
	return "shop"
}

func normalizeShopCSV(raw string) ([]string, string, error) {
	s := strings.ReplaceAll(strings.TrimSpace(raw), ";", ",")
	if s == "" {
		return nil, "", fmt.Errorf("daftar nilai tidak boleh kosong")
	}
	parts := strings.Split(s, ",")
	out := make([]string, 0, len(parts))
	for _, p := range parts {
		t := strings.TrimSpace(p)
		if t == "" {
			return nil, "", fmt.Errorf("terdapat elemen kosong di daftar (%q)", raw)
		}
		n, err := strconv.Atoi(t)
		if err != nil || n < 0 {
			return nil, "", fmt.Errorf("nilai %q harus berupa angka >= 0", t)
		}
		out = append(out, strconv.Itoa(n))
	}
	return out, strings.Join(out, ","), nil
}

func (g *Gateway) reloadShopHooks(ctx context.Context) (goods int, items int, notified int) {
	if g != nil && g.gmHooks.ReloadShop != nil {
		return g.gmHooks.ReloadShop(ctx)
	}
	return 0, 0, 0
}

func (g *Gateway) gmListShopCatalog(ctx context.Context, w http.ResponseWriter) error {
	items := []map[string]any{}

	rows, err := g.db.Pool.Query(ctx, `
		SELECT item_id, item_name, item_consume, "Item_count_list", price_cash_list, price_gold_list,
		       title_requi, shop_tag, item_visible, discount_percent, sale_type
		  FROM system_shop
		 ORDER BY item_id ASC`)
	if err != nil {
		return err
	}
	for rows.Next() {
		var id, consume, titleReq, tag, disc, saleType int
		var name, countList, cashList, goldList string
		var visible bool
		if rows.Scan(&id, &name, &consume, &countList, &cashList, &goldList, &titleReq, &tag, &visible, &disc, &saleType) == nil {
			items = append(items, map[string]any{
				"source":          "shop",
				"itemId":          id,
				"itemName":        name,
				"itemConsume":     consume,
				"itemCountList":   countList,
				"priceCashList":   cashList,
				"priceGoldList":   goldList,
				"titleRequi":      titleReq,
				"shopTag":         tag,
				"itemVisible":     visible,
				"discountPercent": disc,
				"saleType":        saleType,
			})
		}
	}
	rows.Close()

	effRows, err := g.db.Pool.Query(ctx, `
		SELECT coupon_id, coupon_name, coupon_count_day_list, price_cash_list, price_gold_list,
		       shop_tag, coupon_visible, discount_percent
		  FROM system_shop_effects
		 ORDER BY coupon_id ASC`)
	if err != nil {
		return err
	}
	for effRows.Next() {
		var id, tag, disc int
		var name, countList, cashList, goldList string
		var visible bool
		if effRows.Scan(&id, &name, &countList, &cashList, &goldList, &tag, &visible, &disc) == nil {
			items = append(items, map[string]any{
				"source":          "effect",
				"itemId":          id,
				"itemName":        name,
				"itemConsume":     2,
				"itemCountList":   countList,
				"priceCashList":   cashList,
				"priceGoldList":   goldList,
				"titleRequi":      0,
				"shopTag":         tag,
				"itemVisible":     visible,
				"discountPercent": disc,
				"saleType":        2,
			})
		}
	}
	effRows.Close()

	writeJSON(w, 200, map[string]any{"ok": true, "total": len(items), "items": items})
	return nil
}

type gmShopBody struct {
	Source          string `json:"source"`
	ItemID          int    `json:"itemId"`
	ItemName        string `json:"itemName"`
	ItemConsume     int    `json:"itemConsume"`
	ItemCountList   string `json:"itemCountList"`
	PriceCashList   string `json:"priceCashList"`
	PriceGoldList   string `json:"priceGoldList"`
	TitleRequi      int    `json:"titleRequi"`
	ShopTag         int    `json:"shopTag"`
	ItemVisible     bool   `json:"itemVisible"`
	DiscountPercent int    `json:"discountPercent"`
	SaleType        int    `json:"saleType"`
}

func validateShopBodyLists(b *gmShopBody, src string) error {
	if strings.TrimSpace(b.ItemCountList) == "" {
		if src == "effect" {
			b.ItemCountList = "1,3,7"
		} else {
			b.ItemCountList = "86400,259200,604800"
		}
	}
	if strings.TrimSpace(b.PriceCashList) == "" {
		b.PriceCashList = "1000,2500,5000"
	}
	if strings.TrimSpace(b.PriceGoldList) == "" {
		b.PriceGoldList = "0,0,0"
	}
	cnts, cntNorm, err := normalizeShopCSV(b.ItemCountList)
	if err != nil {
		return &db.APIError{Status: 400, Message: "Format durasi/jumlah tidak valid: " + err.Error()}
	}
	cashes, cashNorm, err := normalizeShopCSV(b.PriceCashList)
	if err != nil {
		return &db.APIError{Status: 400, Message: "Format harga Cash tidak valid: " + err.Error()}
	}
	golds, goldNorm, err := normalizeShopCSV(b.PriceGoldList)
	if err != nil {
		return &db.APIError{Status: 400, Message: "Format harga Gold tidak valid: " + err.Error()}
	}
	if len(cnts) != len(cashes) || len(cnts) != len(golds) {
		return &db.APIError{Status: 400, Message: fmt.Sprintf("Jumlah varian harus sama (durasi=%d, cash=%d, gold=%d).", len(cnts), len(cashes), len(golds))}
	}
	if src == "effect" {
		for _, c := range cnts {
			v, _ := strconv.Atoi(c)
			if v <= 0 {
				return &db.APIError{Status: 400, Message: "Durasi kupon efek harus >= 1 hari."}
			}
		}
	}
	b.ItemCountList = cntNorm
	b.PriceCashList = cashNorm
	b.PriceGoldList = goldNorm
	return nil
}

func (g *Gateway) gmCreateShopItem(ctx context.Context, w http.ResponseWriter, r *http.Request, actor *gmActor) error {
	var b gmShopBody
	if err := readGMJSON(r, &b); err != nil {
		return err
	}
	src := normalizeShopSource(b.Source)
	if b.ItemID <= 0 || strings.TrimSpace(b.ItemName) == "" {
		return &db.APIError{Status: 400, Message: "Item ID dan nama item wajib diisi."}
	}
	if err := validateShopBodyLists(&b, src); err != nil {
		return err
	}
	if src == "effect" {
		_, err := g.db.Pool.Exec(ctx, `
			INSERT INTO system_shop_effects (coupon_id, coupon_name, coupon_count_day_list, price_cash_list, price_gold_list, shop_tag, coupon_visible, discount_percent)
			VALUES ($1, $2, $3, $4, $5, $6, $7, $8)`,
			b.ItemID, strings.TrimSpace(b.ItemName), b.ItemCountList, b.PriceCashList, b.PriceGoldList, b.ShopTag, b.ItemVisible, b.DiscountPercent)
		if err != nil {
			return err
		}
	} else {
		_, err := g.db.Pool.Exec(ctx, `
			INSERT INTO system_shop (item_id, item_name, item_consume, "Item_count_list", price_cash_list, price_gold_list, title_requi, shop_tag, item_visible, discount_percent, sale_type)
			VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)`,
			b.ItemID, strings.TrimSpace(b.ItemName), b.ItemConsume, b.ItemCountList, b.PriceCashList, b.PriceGoldList, b.TitleRequi, b.ShopTag, b.ItemVisible, b.DiscountPercent, b.SaleType)
		if err != nil {
			return err
		}
	}
	goods, _, notified := g.reloadShopHooks(ctx)
	g.writeGMAudit(ctx, actor, "shop.create", fmt.Sprintf("%s=%d", src, b.ItemID), b.ItemName)
	writeJSON(w, 201, map[string]any{
		"ok":       true,
		"goods":    goods,
		"notified": notified,
		"message":  fmt.Sprintf("Item shop ditambahkan & langsung aktif (%d barang aktif, %d pemain online diperbarui).", goods, notified),
	})
	return nil
}

func (g *Gateway) gmUpdateShopItem(ctx context.Context, w http.ResponseWriter, r *http.Request, actor *gmActor, itemID int) error {
	var b gmShopBody
	if err := readGMJSON(r, &b); err != nil {
		return err
	}
	src := normalizeShopSource(b.Source)
	if strings.TrimSpace(b.ItemName) == "" {
		return &db.APIError{Status: 400, Message: "Nama item wajib diisi."}
	}
	if err := validateShopBodyLists(&b, src); err != nil {
		return err
	}
	var rowsAffected int64
	if src == "effect" {
		tag, err := g.db.Pool.Exec(ctx, `
			UPDATE system_shop_effects
			   SET coupon_name=$2, coupon_count_day_list=$3, price_cash_list=$4, price_gold_list=$5,
			       shop_tag=$6, coupon_visible=$7, discount_percent=$8
			 WHERE coupon_id=$1`,
			itemID, strings.TrimSpace(b.ItemName), b.ItemCountList, b.PriceCashList, b.PriceGoldList,
			b.ShopTag, b.ItemVisible, b.DiscountPercent)
		if err != nil {
			return err
		}
		rowsAffected = tag.RowsAffected()
	} else {
		tag, err := g.db.Pool.Exec(ctx, `
			UPDATE system_shop
			   SET item_name=$2, item_consume=$3, "Item_count_list"=$4, price_cash_list=$5, price_gold_list=$6,
			       title_requi=$7, shop_tag=$8, item_visible=$9, discount_percent=$10, sale_type=$11
			 WHERE item_id=$1`,
			itemID, strings.TrimSpace(b.ItemName), b.ItemConsume, b.ItemCountList, b.PriceCashList, b.PriceGoldList,
			b.TitleRequi, b.ShopTag, b.ItemVisible, b.DiscountPercent, b.SaleType)
		if err != nil {
			return err
		}
		rowsAffected = tag.RowsAffected()
	}
	if rowsAffected == 0 {
		return &db.APIError{Status: 404, Message: "Item shop tidak ditemukan."}
	}
	goods, _, notified := g.reloadShopHooks(ctx)
	g.writeGMAudit(ctx, actor, "shop.update", fmt.Sprintf("%s=%d", src, itemID), fmt.Sprintf("visible=%v cash=%s gold=%s", b.ItemVisible, b.PriceCashList, b.PriceGoldList))
	writeJSON(w, 200, map[string]any{
		"ok":       true,
		"goods":    goods,
		"notified": notified,
		"message":  fmt.Sprintf("Item shop diperbarui & langsung diterapkan (%d barang aktif, %d pemain online diperbarui).", goods, notified),
	})
	return nil
}

func (g *Gateway) gmToggleShopVisibility(ctx context.Context, w http.ResponseWriter, r *http.Request, actor *gmActor, itemID int) error {
	var body struct {
		ItemVisible bool   `json:"itemVisible"`
		Source      string `json:"source"`
	}
	if err := readGMJSON(r, &body); err != nil {
		return err
	}
	src := normalizeShopSource(body.Source)
	var rowsAffected int64
	if src == "effect" {
		tag, err := g.db.Pool.Exec(ctx, `UPDATE system_shop_effects SET coupon_visible=$2 WHERE coupon_id=$1`, itemID, body.ItemVisible)
		if err != nil {
			return err
		}
		rowsAffected = tag.RowsAffected()
	} else {
		tag, err := g.db.Pool.Exec(ctx, `UPDATE system_shop SET item_visible=$2 WHERE item_id=$1`, itemID, body.ItemVisible)
		if err != nil {
			return err
		}
		rowsAffected = tag.RowsAffected()
	}
	if rowsAffected == 0 {
		return &db.APIError{Status: 404, Message: "Item shop tidak ditemukan."}
	}
	goods, _, notified := g.reloadShopHooks(ctx)
	g.writeGMAudit(ctx, actor, "shop.toggle", fmt.Sprintf("%s=%d", src, itemID), fmt.Sprintf("visible=%v", body.ItemVisible))
	statusText := "DINONAKTIFKAN (OFF)"
	if body.ItemVisible {
		statusText = "DIAKTIFKAN (ON)"
	}
	writeJSON(w, 200, map[string]any{
		"ok":          true,
		"itemId":      itemID,
		"source":      src,
		"itemVisible": body.ItemVisible,
		"goods":       goods,
		"notified":    notified,
		"message":     fmt.Sprintf("Item #%d %s (%d barang aktif, %d pemain online diperbarui).", itemID, statusText, goods, notified),
	})
	return nil
}

func (g *Gateway) gmBulkShopVisibility(ctx context.Context, w http.ResponseWriter, r *http.Request, actor *gmActor) error {
	var body struct {
		Items []struct {
			ItemID int    `json:"itemId"`
			Source string `json:"source"`
		} `json:"items"`
		ItemVisible bool `json:"itemVisible"`
	}
	if err := readGMJSON(r, &body); err != nil {
		return err
	}
	if len(body.Items) == 0 || len(body.Items) > 200 {
		return &db.APIError{Status: 400, Message: "Pilih antara 1 sampai 200 item untuk aksi massal."}
	}
	tx, err := g.db.Pool.Begin(ctx)
	if err != nil {
		return err
	}
	defer tx.Rollback(ctx)

	var updated int64
	for _, it := range body.Items {
		if it.ItemID <= 0 {
			continue
		}
		src := normalizeShopSource(it.Source)
		if src == "effect" {
			tag, e := tx.Exec(ctx, `UPDATE system_shop_effects SET coupon_visible=$2 WHERE coupon_id=$1`, it.ItemID, body.ItemVisible)
			if e != nil {
				return e
			}
			updated += tag.RowsAffected()
		} else {
			tag, e := tx.Exec(ctx, `UPDATE system_shop SET item_visible=$2 WHERE item_id=$1`, it.ItemID, body.ItemVisible)
			if e != nil {
				return e
			}
			updated += tag.RowsAffected()
		}
	}
	if err := tx.Commit(ctx); err != nil {
		return err
	}
	goods, _, notified := g.reloadShopHooks(ctx)
	g.writeGMAudit(ctx, actor, "shop.bulk_toggle", fmt.Sprintf("count=%d", updated), fmt.Sprintf("visible=%v", body.ItemVisible))
	statusText := "dimatikan (OFF)"
	if body.ItemVisible {
		statusText = "diaktifkan (ON)"
	}
	writeJSON(w, 200, map[string]any{
		"ok":          true,
		"updated":     updated,
		"itemVisible": body.ItemVisible,
		"goods":       goods,
		"notified":    notified,
		"message":     fmt.Sprintf("%d item berhasil %s (%d barang aktif, %d pemain online diperbarui).", updated, statusText, goods, notified),
	})
	return nil
}

func (g *Gateway) gmDeleteShopItem(ctx context.Context, w http.ResponseWriter, r *http.Request, actor *gmActor, itemID int) error {
	src := normalizeShopSource(r.URL.Query().Get("source"))
	var rowsAffected int64
	if src == "effect" {
		tag, err := g.db.Pool.Exec(ctx, `DELETE FROM system_shop_effects WHERE coupon_id=$1`, itemID)
		if err != nil {
			return err
		}
		rowsAffected = tag.RowsAffected()
	} else {
		tag, err := g.db.Pool.Exec(ctx, `DELETE FROM system_shop WHERE item_id=$1`, itemID)
		if err != nil {
			return err
		}
		rowsAffected = tag.RowsAffected()
	}
	if rowsAffected == 0 {
		return &db.APIError{Status: 404, Message: "Item shop tidak ditemukan."}
	}
	goods, _, notified := g.reloadShopHooks(ctx)
	g.writeGMAudit(ctx, actor, "shop.delete", fmt.Sprintf("%s=%d", src, itemID), "")
	writeJSON(w, 200, map[string]any{
		"ok":       true,
		"goods":    goods,
		"notified": notified,
		"message":  fmt.Sprintf("Item shop dihapus & katalog di-reload (%d barang aktif, %d pemain online diperbarui).", goods, notified),
	})
	return nil
}

func (g *Gateway) gmListVIPCatalog(ctx context.Context, w http.ResponseWriter) error {
	eff := g.effectiveVIPCatalog(ctx)
	dbCount := 0
	_ = g.db.Pool.QueryRow(ctx, `SELECT count(*) FROM pb_gm_vip_items`).Scan(&dbCount)
	rows, err := g.db.Pool.Query(ctx, `
		SELECT item_id, name, category, days, cash, min_vip, note, active, sort_order
		  FROM pb_gm_vip_items
		 ORDER BY sort_order ASC, item_id ASC`)
	custom := []map[string]any{}
	if err == nil {
		defer rows.Close()
		for rows.Next() {
			var it VipCatalogItem
			var active bool
			var order int
			if rows.Scan(&it.ItemID, &it.Name, &it.Category, &it.Days, &it.Cash, &it.MinVIP, &it.Note, &active, &order) == nil {
				custom = append(custom, map[string]any{
					"itemId": it.ItemID, "name": it.Name, "category": it.Category,
					"days": it.Days, "cash": it.Cash, "minVip": it.MinVIP,
					"note": it.Note, "active": active, "sortOrder": order,
				})
			}
		}
	}
	writeJSON(w, 200, map[string]any{"ok": true, "effective": eff, "customRows": custom, "dbCount": dbCount})
	return nil
}

func (g *Gateway) gmSeedVIPCatalog(ctx context.Context, w http.ResponseWriter, actor *gmActor) error {
	for idx, it := range VIPCatalog {
		_, _ = g.db.Pool.Exec(ctx, `
			INSERT INTO pb_gm_vip_items (item_id, name, category, days, cash, min_vip, note, active, sort_order)
			VALUES ($1, $2, $3, $4, $5, $6, $7, true, $8)
			ON CONFLICT (item_id) DO NOTHING`,
			it.ItemID, it.Name, it.Category, it.Days, it.Cash, it.MinVIP, it.Note, idx+1)
	}
	g.writeGMAudit(ctx, actor, "vip.seed", "pb_gm_vip_items", fmt.Sprintf("count=%d", len(VIPCatalog)))
	writeJSON(w, 200, map[string]any{"ok": true, "message": "Katalog VIP bawaan berhasil disinkronkan ke database."})
	return nil
}

func (g *Gateway) gmUpsertVIPItem(ctx context.Context, w http.ResponseWriter, r *http.Request, actor *gmActor, idOverride int) error {
	var body struct {
		ItemID    int    `json:"itemId"`
		Name      string `json:"name"`
		Category  string `json:"category"`
		Days      int    `json:"days"`
		Cash      int    `json:"cash"`
		MinVIP    int    `json:"minVip"`
		Note      string `json:"note"`
		Active    bool   `json:"active"`
		SortOrder int    `json:"sortOrder"`
	}
	if err := readGMJSON(r, &body); err != nil {
		return err
	}
	if idOverride > 0 {
		body.ItemID = idOverride
	}
	if body.ItemID <= 0 || strings.TrimSpace(body.Name) == "" {
		return &db.APIError{Status: 400, Message: "Item ID dan nama VIP item wajib diisi."}
	}
	if body.Days < 1 {
		body.Days = 3
	}
	if body.Category == "" {
		body.Category = "VIP Spesial"
	}
	_, err := g.db.Pool.Exec(ctx, `
		INSERT INTO pb_gm_vip_items (item_id, name, category, days, cash, min_vip, note, active, sort_order)
		VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
		ON CONFLICT (item_id) DO UPDATE SET
			name=$2, category=$3, days=$4, cash=$5, min_vip=$6, note=$7, active=$8, sort_order=$9`,
		body.ItemID, strings.TrimSpace(body.Name), body.Category, body.Days, body.Cash, body.MinVIP, body.Note, body.Active, body.SortOrder)
	if err != nil {
		return err
	}
	g.writeGMAudit(ctx, actor, "vip.upsert", fmt.Sprintf("item=%d", body.ItemID), body.Name)
	writeJSON(w, 200, map[string]any{"ok": true, "message": "Item VIP berhasil disimpan."})
	return nil
}

func (g *Gateway) gmDeleteVIPItem(ctx context.Context, w http.ResponseWriter, actor *gmActor, itemID int) error {
	_, _ = g.db.Pool.Exec(ctx, `DELETE FROM pb_gm_vip_items WHERE item_id=$1`, itemID)
	g.writeGMAudit(ctx, actor, "vip.delete", fmt.Sprintf("item=%d", itemID), "")
	writeJSON(w, 200, map[string]any{"ok": true, "message": "Override VIP item dihapus."})
	return nil
}

func (g *Gateway) gmListRedeem(ctx context.Context, w http.ResponseWriter) error {
	builtins := make([]map[string]any, 0, len(RedeemCodes))
	for k, v := range RedeemCodes {
		builtins = append(builtins, map[string]any{
			"code": k, "label": v.Label, "gold": v.Gold, "cash": v.Cash,
			"vipTier": v.VipTier, "itemId": v.ItemID, "itemName": v.ItemName, "itemDays": v.ItemDays,
			"builtin": true,
		})
	}
	rows, err := g.db.Pool.Query(ctx, `
		SELECT code, label, gold, cash, vip_tier, item_id, item_name, item_days, active
		  FROM pb_gm_redeem_codes
		 ORDER BY created_at DESC`)
	custom := []map[string]any{}
	if err == nil {
		defer rows.Close()
		for rows.Next() {
			var code, lbl, iname string
			var gold, cash, vip, iid, idays int
			var active bool
			if rows.Scan(&code, &lbl, &gold, &cash, &vip, &iid, &iname, &idays, &active) == nil {
				custom = append(custom, map[string]any{
					"code": code, "label": lbl, "gold": gold, "cash": cash,
					"vipTier": vip, "itemId": iid, "itemName": iname, "itemDays": idays,
					"active": active,
				})
			}
		}
	}
	writeJSON(w, 200, map[string]any{"ok": true, "custom": custom, "builtin": builtins})
	return nil
}

func (g *Gateway) gmUpsertRedeem(ctx context.Context, w http.ResponseWriter, r *http.Request, actor *gmActor, codeOverride string) error {
	var body struct {
		Code     string `json:"code"`
		Label    string `json:"label"`
		Gold     int    `json:"gold"`
		Cash     int    `json:"cash"`
		VipTier  int    `json:"vipTier"`
		ItemID   int    `json:"itemId"`
		ItemName string `json:"itemName"`
		ItemDays int    `json:"itemDays"`
		Active   bool   `json:"active"`
	}
	if err := readGMJSON(r, &body); err != nil {
		return err
	}
	code := strings.ToUpper(strings.TrimSpace(body.Code))
	if codeOverride != "" {
		code = codeOverride
	}
	if code == "" || len(code) > 32 {
		return &db.APIError{Status: 400, Message: "Kode redeem wajib 1–32 karakter."}
	}
	if strings.TrimSpace(body.Label) == "" {
		body.Label = "Hadiah Kode Redeem " + code
	}
	_, err := g.db.Pool.Exec(ctx, `
		INSERT INTO pb_gm_redeem_codes (code, label, gold, cash, vip_tier, item_id, item_name, item_days, active)
		VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
		ON CONFLICT (code) DO UPDATE SET
			label=$2, gold=$3, cash=$4, vip_tier=$5, item_id=$6, item_name=$7, item_days=$8, active=$9`,
		code, body.Label, body.Gold, body.Cash, body.VipTier, body.ItemID, body.ItemName, body.ItemDays, body.Active)
	if err != nil {
		return err
	}
	g.writeGMAudit(ctx, actor, "redeem.upsert", code, fmt.Sprintf("gold=%d cash=%d item=%d active=%v", body.Gold, body.Cash, body.ItemID, body.Active))
	writeJSON(w, 200, map[string]any{"ok": true, "message": fmt.Sprintf("Kode %s berhasil disimpan.", code)})
	return nil
}

func (g *Gateway) gmDeleteRedeem(ctx context.Context, w http.ResponseWriter, actor *gmActor, code string) error {
	_, _ = g.db.Pool.Exec(ctx, `DELETE FROM pb_gm_redeem_codes WHERE code=$1`, code)
	g.writeGMAudit(ctx, actor, "redeem.delete", code, "")
	writeJSON(w, 200, map[string]any{"ok": true, "message": fmt.Sprintf("Kode %s dihapus.", code)})
	return nil
}

func (g *Gateway) gmListClans(ctx context.Context, w http.ResponseWriter, r *http.Request) error {
	q := strings.TrimSpace(r.URL.Query().Get("q"))
	where := "1=1"
	args := []any{}
	if q != "" {
		where = "LOWER(c.name) LIKE $1"
		args = append(args, "%"+strings.ToLower(q)+"%")
	}
	rows, err := g.db.Pool.Query(ctx, fmt.Sprintf(`
		SELECT c.id, COALESCE(c.name,''), c.rank, c.exp, c.point, c.owner_id, COALESCE(a.nickname,''),
		       c.max_players, COALESCE(c.info,''), COALESCE(c.news,''),
		       (SELECT count(*) FROM accounts m WHERE m.clan_id = c.id) AS members
		  FROM system_clan c
		  LEFT JOIN accounts a ON a.player_id = c.owner_id
		 WHERE %s
		 ORDER BY c.id ASC
		 LIMIT 100`, where), args...)
	if err != nil {
		return err
	}
	defer rows.Close()
	clans := []map[string]any{}
	for rows.Next() {
		var id, rank, exp, pt, maxP, members int
		var ownerID int64
		var name, ownerNick, info, news string
		if rows.Scan(&id, &name, &rank, &exp, &pt, &ownerID, &ownerNick, &maxP, &info, &news, &members) == nil {
			clans = append(clans, map[string]any{
				"id": id, "name": name, "rank": rank, "exp": exp, "points": pt,
				"ownerId": ownerID, "ownerNick": ownerNick, "maxPlayers": maxP,
				"members": members, "info": info, "news": news,
			})
		}
	}
	writeJSON(w, 200, map[string]any{"ok": true, "clans": clans})
	return nil
}

func (g *Gateway) gmUpdateClan(ctx context.Context, w http.ResponseWriter, r *http.Request, actor *gmActor, cid int) error {
	var body struct {
		Name       string `json:"name"`
		Rank       int    `json:"rank"`
		Exp        int    `json:"exp"`
		Points     int    `json:"points"`
		MaxPlayers int    `json:"maxPlayers"`
		Info       string `json:"info"`
		News       string `json:"news"`
	}
	if err := readGMJSON(r, &body); err != nil {
		return err
	}
	tag, err := g.db.Pool.Exec(ctx, `
		UPDATE system_clan
		   SET name=$2, rank=$3, exp=$4, point=$5, max_players=$6, info=$7, news=$8
		 WHERE id=$1`,
		cid, strings.TrimSpace(body.Name), body.Rank, body.Exp, body.Points, body.MaxPlayers, body.Info, body.News)
	if err != nil || tag.RowsAffected() == 0 {
		return &db.APIError{Status: 404, Message: "Klan tidak ditemukan."}
	}
	g.writeGMAudit(ctx, actor, "clan.update", fmt.Sprintf("clan=%d", cid), body.Name)
	writeJSON(w, 200, map[string]any{"ok": true, "message": "Data klan diperbarui."})
	return nil
}

func (g *Gateway) gmDeleteClan(ctx context.Context, w http.ResponseWriter, actor *gmActor, cid int) error {
	_, _ = g.db.Pool.Exec(ctx, `UPDATE accounts SET clan_id=0, clan_access=0, clan_date=0 WHERE clan_id=$1`, cid)
	_, _ = g.db.Pool.Exec(ctx, `DELETE FROM system_clan_invites WHERE clan_id=$1`, cid)
	tag, err := g.db.Pool.Exec(ctx, `DELETE FROM system_clan WHERE id=$1`, cid)
	if err != nil || tag.RowsAffected() == 0 {
		return &db.APIError{Status: 404, Message: "Klan tidak ditemukan."}
	}
	g.writeGMAudit(ctx, actor, "clan.delete", fmt.Sprintf("clan=%d", cid), "")
	writeJSON(w, 200, map[string]any{"ok": true, "message": "Klan dibubarkan & anggota direset."})
	return nil
}

func (g *Gateway) gmListReports(ctx context.Context, w http.ResponseWriter, r *http.Request) error {
	status := strings.TrimSpace(r.URL.Query().Get("status"))
	where := "1=1"
	args := []any{}
	if status != "" && status != "all" {
		where = "status = $1"
		args = append(args, status)
	}
	rows, err := g.db.Pool.Query(ctx, fmt.Sprintf(`
		SELECT id, reporter_id, reporter_nick, category, target_nick, map_name, description, status, created_at
		  FROM pb_community_reports
		 WHERE %s
		 ORDER BY id DESC
		 LIMIT 100`, where), args...)
	if err != nil {
		return err
	}
	defer rows.Close()
	list := []map[string]any{}
	for rows.Next() {
		var id int
		var repID int64
		var repNick, cat, targ, mp, desc, st string
		var ts time.Time
		if rows.Scan(&id, &repID, &repNick, &cat, &targ, &mp, &desc, &st, &ts) == nil {
			list = append(list, map[string]any{
				"id": id, "reporterId": repID, "reporterNick": repNick, "category": cat,
				"targetNick": targ, "mapName": mp, "description": desc, "status": st,
				"createdAt": ts.Format(time.RFC3339),
			})
		}
	}
	writeJSON(w, 200, map[string]any{"ok": true, "reports": list})
	return nil
}

func (g *Gateway) gmUpdateReport(ctx context.Context, w http.ResponseWriter, r *http.Request, actor *gmActor, rid int) error {
	var body struct {
		Status string `json:"status"`
	}
	if err := readGMJSON(r, &body); err != nil {
		return err
	}
	st := strings.TrimSpace(body.Status)
	if st != "open" && st != "resolved" && st != "dismissed" {
		return &db.APIError{Status: 400, Message: "Status harus open, resolved, atau dismissed."}
	}
	tag, err := g.db.Pool.Exec(ctx, `UPDATE pb_community_reports SET status=$2 WHERE id=$1`, rid, st)
	if err != nil || tag.RowsAffected() == 0 {
		return &db.APIError{Status: 404, Message: "Laporan tidak ditemukan."}
	}
	g.writeGMAudit(ctx, actor, "report.update", fmt.Sprintf("report=%d", rid), "status="+st)
	writeJSON(w, 200, map[string]any{"ok": true, "message": "Status laporan diperbarui."})
	return nil
}

func (g *Gateway) gmDeleteReport(ctx context.Context, w http.ResponseWriter, actor *gmActor, rid int) error {
	tag, err := g.db.Pool.Exec(ctx, `DELETE FROM pb_community_reports WHERE id=$1`, rid)
	if err != nil || tag.RowsAffected() == 0 {
		return &db.APIError{Status: 404, Message: "Laporan tidak ditemukan."}
	}
	g.writeGMAudit(ctx, actor, "report.delete", fmt.Sprintf("report=%d", rid), "")
	writeJSON(w, 200, map[string]any{"ok": true, "message": "Laporan dihapus."})
	return nil
}

func (g *Gateway) gmListAudit(ctx context.Context, w http.ResponseWriter, r *http.Request) error {
	limit, _ := strconv.Atoi(r.URL.Query().Get("limit"))
	if limit < 1 || limit > 200 {
		limit = 60
	}
	rows, err := g.db.Pool.Query(ctx, `
		SELECT id, actor_id, actor_nick, actor_level, action, target, detail, created_at
		  FROM pb_gm_audit_log
		 ORDER BY id DESC
		 LIMIT $1`, limit)
	if err != nil {
		return err
	}
	defer rows.Close()
	logs := []map[string]any{}
	for rows.Next() {
		var id, actorID int64
		var nick, action, target, detail string
		var lvl int
		var ts time.Time
		if rows.Scan(&id, &actorID, &nick, &lvl, &action, &target, &detail, &ts) == nil {
			logs = append(logs, map[string]any{
				"id": id, "actorId": actorID, "actorNick": nick, "actorLevel": lvl,
				"action": action, "target": target, "detail": detail,
				"createdAt": ts.Format(time.RFC3339),
			})
		}
	}
	writeJSON(w, 200, map[string]any{"ok": true, "logs": logs})
	return nil
}

func (g *Gateway) gmListAnticheat(ctx context.Context, w http.ResponseWriter) error {
	detections := []map[string]any{}
	if rows, err := g.db.Pool.Query(ctx, `
		SELECT d.id, COALESCE(d.player_id,0), COALESCE(a.nickname,''), COALESCE(d.hwid,''), COALESCE(d.ip_address,''),
		       d.detection_type, d.detected_item, d.action_taken, d.detected_at, COALESCE(d.details,'')
		  FROM anticheat_detections d
		  LEFT JOIN accounts a ON a.player_id = d.player_id
		 ORDER BY d.id DESC
		 LIMIT 100`); err == nil {
		defer rows.Close()
		for rows.Next() {
			var id, pid int64
			var nick, hwid, ip, detType, item, action, details string
			var ts time.Time
			if rows.Scan(&id, &pid, &nick, &hwid, &ip, &detType, &item, &action, &ts, &details) == nil {
				detections = append(detections, map[string]any{
					"id":            id,
					"playerId":      pid,
					"nickname":      nick,
					"hwid":          hwid,
					"ipAddress":     ip,
					"detectionType": detType,
					"detectedItem":  item,
					"actionTaken":   action,
					"detectedAt":    ts.Format(time.RFC3339),
					"details":       details,
				})
			}
		}
	}

	bans := []map[string]any{}
	if rows, err := g.db.Pool.Query(ctx, `
		SELECT id, hwid, COALESCE(reason,''), COALESCE(banned_by,''), banned_at, expires_at
		  FROM banned_hwid
		 WHERE expires_at IS NULL OR expires_at > now()
		 ORDER BY id DESC
		 LIMIT 100`); err == nil {
		defer rows.Close()
		for rows.Next() {
			var id int64
			var hwid, reason, by string
			var at time.Time
			var exp *time.Time
			if rows.Scan(&id, &hwid, &reason, &by, &at, &exp) == nil {
				expStr := ""
				if exp != nil {
					expStr = exp.Format(time.RFC3339)
				}
				bans = append(bans, map[string]any{
					"id":        id,
					"hwid":      hwid,
					"reason":    reason,
					"bannedBy":  by,
					"bannedAt":  at.Format(time.RFC3339),
					"expiresAt": expStr,
				})
			}
		}
	}

	writeJSON(w, 200, map[string]any{"ok": true, "detections": detections, "deviceBans": bans})
	return nil
}

func (g *Gateway) gmBanDeviceManual(ctx context.Context, w http.ResponseWriter, r *http.Request, actor *gmActor) error {
	var body struct {
		PlayerID int64  `json:"playerId"`
		HWID     string `json:"hwid"`
		Days     int    `json:"days"`
		Reason   string `json:"reason"`
	}
	if err := readGMJSON(r, &body); err != nil {
		return err
	}
	hwid := db.SanitizeDeviceID(body.HWID)
	if hwid == "" && body.PlayerID <= 0 {
		return &db.APIError{Status: 400, Message: "Isi Device ID (HWID) atau Player ID."}
	}
	reason := strings.TrimSpace(body.Reason)
	if reason == "" {
		reason = "GM Device Ban"
	}
	cnt, err := g.db.BanDevice(ctx, body.PlayerID, hwid, reason, actor.Nickname, body.Days)
	if err != nil {
		return err
	}
	if cnt == 0 {
		return &db.APIError{Status: 400, Message: "Tidak ditemukan Device ID untuk pemain tersebut."}
	}
	if body.PlayerID > 0 && g.kickGame != nil {
		g.kickGame(body.PlayerID)
	}
	g.writeGMAudit(ctx, actor, "device.ban", fmt.Sprintf("pid=%d hwid=%s", body.PlayerID, hwid), fmt.Sprintf("count=%d days=%d reason=%s", cnt, body.Days, reason))
	writeJSON(w, 200, map[string]any{"ok": true, "count": cnt, "message": fmt.Sprintf("%d device berhasil di-ban.", cnt)})
	return nil
}

func (g *Gateway) gmDeleteDeviceBan(ctx context.Context, w http.ResponseWriter, actor *gmActor, banID int64) error {
	if err := g.db.UnbanHWIDByID(ctx, banID); err != nil {
		return err
	}
	g.writeGMAudit(ctx, actor, "device.unban", fmt.Sprintf("ban_id=%d", banID), "")
	writeJSON(w, 200, map[string]any{"ok": true, "message": "Device ban berhasil dicabut."})
	return nil
}
