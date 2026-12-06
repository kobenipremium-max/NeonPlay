package web

import (
	"context"
	"fmt"
	"net/http"
	"strconv"
	"strings"
	"sync"
	"time"

	"pb-go/internal/db"
	"pb-go/internal/shared"
)

type LiveMatchDTO struct {
	ServerID    int    `json:"serverId"`
	ChannelID   int    `json:"channelId"`
	RoomID      int    `json:"roomId"`
	RoomKey     string `json:"roomKey"`
	Name        string `json:"name"`
	MapID       int    `json:"mapId"`
	MapName     string `json:"mapName"`
	Mode        string `json:"mode"`
	Players     int    `json:"players"`
	MaxPlayers  int    `json:"maxPlayers"`
	RedScore    int    `json:"redScore"`
	BlueScore   int    `json:"blueScore"`
	State       string `json:"state"`
	IsBot       bool   `json:"isBot"`
	HasPassword bool   `json:"hasPassword"`
}

type LiveMatchesFn func() ([]LiveMatchDTO, int)

type rankingRow struct {
	Position  int    `json:"position"`
	PlayerID  int64  `json:"playerId"`
	Nickname  string `json:"nickname"`
	Rank      int    `json:"rank"`
	Exp       int    `json:"exp"`
	Kills     int    `json:"kills"`
	Deaths    int    `json:"deaths"`
	Headshots int    `json:"headshots"`
	Matches   int    `json:"matches"`
	Wins      int    `json:"wins"`
	VipTier   int    `json:"vipTier"`
	KDRatio   int    `json:"kdRatio"`
	HSRate    int    `json:"hsRate"`
}

type reportRow struct {
	ID           int    `json:"id"`
	ReporterNick string `json:"reporterNick"`
	Category     string `json:"category"`
	TargetNick   string `json:"targetNick"`
	MapName      string `json:"mapName"`
	Description  string `json:"description"`
	Status       string `json:"status"`
	CreatedAt    string `json:"createdAt"`
}

var (
	reportsTableOnce sync.Once
	reportLastMu     sync.Mutex
	reportLastAt     = make(map[int64]time.Time)
)

func activePortalEvent() map[string]any {
	return map[string]any{
		"active":         true,
		"label":          fmt.Sprintf("EXP x%d · Gold x%d · VIP Shop 3 Hari", shared.MatchExpMultiplier, shared.MatchGoldMultiplier),
		"expMultiplier":  shared.MatchExpMultiplier,
		"goldMultiplier": shared.MatchGoldMultiplier,
	}
}

func (g *Gateway) SetLiveMatchesFn(fn LiveMatchesFn) {
	g.liveMatchesFn = fn
}

func (g *Gateway) handleRanking(w http.ResponseWriter, r *http.Request) error {
	ctx := r.Context()
	sortBy := strings.ToLower(strings.TrimSpace(r.URL.Query().Get("sort")))
	orderClause := "a.experience DESC, COALESCE(s.kills_count,0) DESC, a.player_id ASC"
	switch sortBy {
	case "kills":
		orderClause = "COALESCE(s.kills_count,0) DESC, a.experience DESC, a.player_id ASC"
	case "hs":
		orderClause = "CASE WHEN COALESCE(s.kills_count,0) > 0 THEN (COALESCE(s.headshots_count,0)::float / s.kills_count) ELSE 0 END DESC, COALESCE(s.headshots_count,0) DESC, a.experience DESC"
	default:
		sortBy = "exp"
	}

	limit := 50
	if raw := strings.TrimSpace(r.URL.Query().Get("limit")); raw != "" {
		if v, err := strconv.Atoi(raw); err == nil && v > 0 {
			if v > 100 {
				v = 100
			}
			limit = v
		}
	}

	query := fmt.Sprintf(`
		SELECT a.player_id,
		       COALESCE(a.nickname,''),
		       COALESCE(a.rank,0),
		       COALESCE(a.experience,0),
		       COALESCE(a.pc_cafe,0),
		       COALESCE(s.matches,0),
		       COALESCE(s.match_wins,0),
		       COALESCE(s.kills_count,0),
		       COALESCE(s.deaths_count,0),
		       COALESCE(s.headshots_count,0)
		  FROM accounts a
		  LEFT JOIN player_stat_basics s ON s.owner_id = a.player_id
		 WHERE TRIM(COALESCE(a.nickname,'')) <> ''
		 ORDER BY %s
		 LIMIT $1`, orderClause)

	rows, err := g.db.Pool.Query(ctx, query, limit)
	if err != nil {
		return err
	}
	defer rows.Close()

	players := make([]rankingRow, 0, limit)
	pos := 0
	for rows.Next() {
		pos++
		var row rankingRow
		row.Position = pos
		if err := rows.Scan(
			&row.PlayerID, &row.Nickname, &row.Rank, &row.Exp, &row.VipTier,
			&row.Matches, &row.Wins, &row.Kills, &row.Deaths, &row.Headshots,
		); err != nil {
			return err
		}
		if row.Kills+row.Deaths > 0 {
			row.KDRatio = (row.Kills * 100) / (row.Kills + row.Deaths)
		}
		if row.Kills > 0 {
			row.HSRate = (row.Headshots * 100) / row.Kills
		}
		players = append(players, row)
	}
	if err := rows.Err(); err != nil {
		return err
	}

	w.Header().Set("Cache-Control", "no-store")
	writeJSON(w, 200, map[string]any{
		"ok":      true,
		"sort":    sortBy,
		"event":   activePortalEvent(),
		"players": players,
	})
	return nil
}

func (g *Gateway) handleLiveMatches(w http.ResponseWriter, r *http.Request) error {
	var matches []LiveMatchDTO
	online := 0
	if g.liveMatchesFn != nil {
		matches, online = g.liveMatchesFn()
	}
	if matches == nil {
		matches = []LiveMatchDTO{}
	}
	w.Header().Set("Cache-Control", "no-store")
	writeJSON(w, 200, map[string]any{
		"ok":            true,
		"onlinePlayers": online,
		"event":         activePortalEvent(),
		"matches":       matches,
	})
	return nil
}

func (g *Gateway) handleSimStats(w http.ResponseWriter, r *http.Request) error {
	w.Header().Set("Cache-Control", "no-store")
	if g.simStatsFn == nil {
		writeJSON(w, 200, map[string]any{"ok": true, "enabled": false})
		return nil
	}
	writeJSON(w, 200, map[string]any{
		"ok":    true,
		"stats": g.simStatsFn(),
	})
	return nil
}

func (g *Gateway) ensureReportsTable(ctx context.Context) {
	if g.db == nil || g.db.Pool == nil {
		return
	}
	reportsTableOnce.Do(func() {
		_, err := g.db.Pool.Exec(ctx, `
			CREATE TABLE IF NOT EXISTS pb_community_reports (
				id SERIAL PRIMARY KEY,
				reporter_id BIGINT NOT NULL,
				reporter_nick TEXT NOT NULL,
				category TEXT NOT NULL,
				target_nick TEXT NOT NULL DEFAULT '',
				map_name TEXT NOT NULL DEFAULT '',
				description TEXT NOT NULL,
				status TEXT NOT NULL DEFAULT 'open',
				created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
			)`)
		if err != nil && g.logger != nil {
			g.logger.Printf("[web-go] ensure pb_community_reports failed: %v", err)
		}
	})
}

func validateReportInput(category, targetNick, mapName, description string) (string, string, string, string, error) {
	cat := strings.ToLower(strings.TrimSpace(category))
	switch cat {
	case "bug", "cheat", "suggestion":
	default:
		return "", "", "", "", &db.APIError{Status: 400, Message: "Kategori laporan harus bug, cheat, atau suggestion."}
	}
	target := strings.TrimSpace(targetNick)
	if len(target) > 32 {
		target = target[:32]
	}
	mName := strings.TrimSpace(mapName)
	if len(mName) > 48 {
		mName = mName[:48]
	}
	desc := strings.TrimSpace(description)
	if len(desc) < 5 || len(desc) > 500 {
		return "", "", "", "", &db.APIError{Status: 400, Message: "Deskripsi laporan minimal 5 karakter dan maksimal 500 karakter."}
	}
	return cat, target, mName, desc, nil
}

func (g *Gateway) handleReports(w http.ResponseWriter, r *http.Request) error {
	ctx := r.Context()
	g.ensureReportsTable(ctx)

	if r.Method == http.MethodGet {
		rows, err := g.db.Pool.Query(ctx, `
			SELECT id, COALESCE(reporter_nick,''), COALESCE(category,'bug'), COALESCE(target_nick,''),
			       COALESCE(map_name,''), COALESCE(description,''), COALESCE(status,'open'),
			       to_char(created_at AT TIME ZONE 'Asia/Jakarta', 'YYYY-MM-DD HH24:MI')
			  FROM pb_community_reports
			 ORDER BY id DESC
			 LIMIT 30`)
		if err != nil {
			return err
		}
		defer rows.Close()
		reports := make([]reportRow, 0, 16)
		for rows.Next() {
			var row reportRow
			if err := rows.Scan(&row.ID, &row.ReporterNick, &row.Category, &row.TargetNick, &row.MapName, &row.Description, &row.Status, &row.CreatedAt); err != nil {
				return err
			}
			reports = append(reports, row)
		}
		if err := rows.Err(); err != nil {
			return err
		}
		w.Header().Set("Cache-Control", "no-store")
		writeJSON(w, 200, map[string]any{"ok": true, "reports": reports})
		return nil
	}

	if r.Method == http.MethodPost {
		acc, err := g.authPrivateAccount(ctx, r)
		if err != nil {
			return err
		}
		var body struct {
			Category    string `json:"category"`
			TargetNick  string `json:"targetNick"`
			MapName     string `json:"mapName"`
			Description string `json:"description"`
		}
		if err := readJSON(r, &body); err != nil {
			return err
		}
		cat, target, mName, desc, err := validateReportInput(body.Category, body.TargetNick, body.MapName, body.Description)
		if err != nil {
			return err
		}

		now := time.Now()
		reportLastMu.Lock()
		last := reportLastAt[acc.PlayerID]
		if !last.IsZero() && now.Sub(last) < 30*time.Second {
			reportLastMu.Unlock()
			wait := int(30 - now.Sub(last).Seconds())
			if wait < 1 {
				wait = 1
			}
			return &db.APIError{Status: 429, Message: fmt.Sprintf("Tunggu %d detik sebelum mengirim laporan lagi.", wait)}
		}
		reportLastAt[acc.PlayerID] = now
		reportLastMu.Unlock()

		var created reportRow
		err = g.db.Pool.QueryRow(ctx, `
			INSERT INTO pb_community_reports (reporter_id, reporter_nick, category, target_nick, map_name, description)
			VALUES ($1, $2, $3, $4, $5, $6)
			RETURNING id, reporter_nick, category, target_nick, map_name, description, status,
			          to_char(created_at AT TIME ZONE 'Asia/Jakarta', 'YYYY-MM-DD HH24:MI')`,
			acc.PlayerID, acc.Nickname, cat, target, mName, desc).
			Scan(&created.ID, &created.ReporterNick, &created.Category, &created.TargetNick, &created.MapName, &created.Description, &created.Status, &created.CreatedAt)
		if err != nil {
			return err
		}
		writeJSON(w, 201, map[string]any{
			"ok":      true,
			"message": "Laporan berhasil dikirim. Terima kasih atas laporannya!",
			"report":  created,
		})
		return nil
	}

	writeJSON(w, 405, map[string]string{"error": "method not allowed"})
	return nil
}
