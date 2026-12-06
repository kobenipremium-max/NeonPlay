package game

import (
	"context"
	"encoding/json"
	"fmt"
	"math"
	"strconv"
	"strings"
	"sync"
	"time"

	"pb-go/internal/proto/pb"
	"pb-go/internal/shared"
)

const (
	bugErrFail  = uint32(0x80000000)
	bugErrLimit = uint32(0x80002001)

	bugMaxText       = 1000
	bugMaxMeta       = 4000
	bugPerHour       = 3
	bugGlobalPerHour = 60
	bugRetentionDays = 30
)

var bugKnownMetaKeys = map[string]bool{
	"roomId": true, "room_id": true, "map": true, "mapName": true, "mode": true,
	"build": true, "clientBuild": true, "client_build": true, "userAgent": true, "user_agent": true, "ua": true,
	"ping": true, "fps": true, "p2pRole": true, "p2p_role": true, "role": true,
	"lastErrors": true, "last_errors": true, "errors": true,
}

type bugRowParsed struct {
	Text        string
	RoomID      *int
	Map         *string
	Mode        *string
	ClientBuild *string
	UserAgent   *string
	Ping        *int
	FPS         *int
	P2PRole     *string
	LastErrors  []string
	Extra       map[string]any
}

var (
	bugBudgetMu    sync.Mutex
	bugBudgetTimes []int64
	bugBusy        = map[int64]bool{}
)

func cleanBugText(s string) string {
	var b strings.Builder
	b.Grow(len(s))
	for _, r := range s {
		if (r >= 0x00 && r <= 0x08) || (r >= 0x0b && r <= 0x1f) || (r >= 0x7f && r <= 0x9f) ||
			(r >= 0x200b && r <= 0x200f) || (r >= 0x202a && r <= 0x202e) || (r >= 0x2066 && r <= 0x2069) || r == 0xfeff {
			continue
		}
		b.WriteRune(r)
	}
	return strings.TrimSpace(b.String())
}

func firstMetaVal(m map[string]any, keys ...string) any {
	for _, k := range keys {
		if v, ok := m[k]; ok && v != nil {
			return v
		}
	}
	return nil
}

func metaStrPtr(v any, maxLen int) *string {
	if v == nil {
		return nil
	}
	var s string
	switch x := v.(type) {
	case string:
		s = x
	case float64, int, int64, bool:
		s = fmt.Sprint(x)
	default:
		return nil
	}
	r := []rune(s)
	if len(r) > maxLen {
		s = string(r[:maxLen])
	}
	if s == "" {
		return nil
	}
	return &s
}

func metaIntPtr(v any) *int {
	if v == nil {
		return nil
	}
	var f float64
	switch x := v.(type) {
	case float64:
		f = x
	case int:
		f = float64(x)
	case int64:
		f = float64(x)
	case string:
		t := strings.TrimSpace(x)
		if t == "" {
			return nil
		}
		n, err := strconv.ParseFloat(t, 64)
		if err != nil {
			return nil
		}
		f = n
	default:
		return nil
	}
	if math.IsNaN(f) || math.IsInf(f, 0) {
		return nil
	}
	n := int(math.Round(f))
	if n > 2147483647 {
		n = 2147483647
	}
	if n < -2147483648 {
		n = -2147483648
	}
	return &n
}

func parseBugReport(textRaw, metaJSON string) *bugRowParsed {
	text := cleanBugText(textRaw)
	if text == "" || len([]rune(text)) > bugMaxText || len([]rune(metaJSON)) > bugMaxMeta {
		return nil
	}
	meta := map[string]any{}
	if strings.TrimSpace(metaJSON) != "" {
		if err := json.Unmarshal([]byte(metaJSON), &meta); err != nil || meta == nil {
			return nil
		}
	}
	extra := map[string]any{}
	for k, v := range meta {
		if !bugKnownMetaKeys[k] {
			extra[k] = v
		}
	}
	var lastErrs []string
	if rawErrs, ok := firstMetaVal(meta, "lastErrors", "last_errors", "errors").([]any); ok {
		start := 0
		if len(rawErrs) > 20 {
			start = len(rawErrs) - 20
		}
		for _, item := range rawErrs[start:] {
			s := fmt.Sprint(item)
			r := []rune(s)
			if len(r) > 500 {
				s = string(r[:500])
			}
			lastErrs = append(lastErrs, s)
		}
	}
	return &bugRowParsed{
		Text:        text,
		RoomID:      metaIntPtr(firstMetaVal(meta, "roomId", "room_id")),
		Map:         metaStrPtr(firstMetaVal(meta, "map", "mapName"), 100),
		Mode:        metaStrPtr(meta["mode"], 100),
		ClientBuild: metaStrPtr(firstMetaVal(meta, "build", "clientBuild", "client_build"), 100),
		UserAgent:   metaStrPtr(firstMetaVal(meta, "userAgent", "user_agent", "ua"), 300),
		Ping:        metaIntPtr(meta["ping"]),
		FPS:         metaIntPtr(meta["fps"]),
		P2PRole:     metaStrPtr(firstMetaVal(meta, "p2pRole", "p2p_role", "role"), 16),
		LastErrors:  lastErrs,
		Extra:       extra,
	}
}

func saveBugReportWire(ctx context.Context, mgr *Manager, p *shared.Account, textRaw, metaJSON string) (errCode uint32, id int) {
	if p == nil {
		return bugErrFail, 0
	}
	row := parseBugReport(textRaw, metaJSON)
	if row == nil {
		return bugErrFail, 0
	}
	nowMs := time.Now().UnixMilli()
	bugBudgetMu.Lock()
	cut := nowMs - 3600*1000
	kept := bugBudgetTimes[:0]
	for _, ts := range bugBudgetTimes {
		if ts > cut {
			kept = append(kept, ts)
		}
	}
	bugBudgetTimes = kept
	if bugBusy[p.PlayerID] || len(bugBudgetTimes) >= bugGlobalPerHour {
		bugBudgetMu.Unlock()
		return bugErrLimit, 0
	}
	bugBudgetTimes = append(bugBudgetTimes, nowMs)
	bugBusy[p.PlayerID] = true
	bugBudgetMu.Unlock()

	stored := false
	defer func() {
		bugBudgetMu.Lock()
		delete(bugBusy, p.PlayerID)
		if !stored {
			for i := len(bugBudgetTimes) - 1; i >= 0; i-- {
				if bugBudgetTimes[i] == nowMs {
					bugBudgetTimes = append(bugBudgetTimes[:i], bugBudgetTimes[i+1:]...)
					break
				}
			}
		}
		bugBudgetMu.Unlock()
	}()

	if mgr == nil || mgr.DB == nil || mgr.DB.Pool == nil {
		stored = true
		return 0, 1
	}
	cntRow, _ := shared.QueryOneMap(ctx, mgr.DB.Pool,
		`SELECT count(*) AS n FROM bug_reports WHERE account_id=$1 AND created_at > now() - interval '1 hour'`,
		strconv.FormatInt(p.PlayerID, 10))
	if shared.AsInt(cntRow["n"]) >= bugPerHour {
		return bugErrLimit, 0
	}

	rm := roomOf(p)
	roomIDArg := row.RoomID
	mapArg := row.Map
	modeArg := row.Mode
	if rm != nil {
		rid := rm.RoomID
		roomIDArg = &rid
		if mapArg == nil {
			ms := strconv.Itoa(rm.MapID)
			mapArg = &ms
		}
		if modeArg == nil {
			mds := strconv.Itoa(rm.RoomType)
			modeArg = &mds
		}
	}
	var lastErrsJSON *string
	if len(row.LastErrors) > 0 {
		if b, err := json.Marshal(row.LastErrors); err == nil {
			s := string(b)
			lastErrsJSON = &s
		}
	}
	var extraJSON *string
	if len(row.Extra) > 0 {
		if b, err := json.Marshal(row.Extra); err == nil {
			s := string(b)
			extraJSON = &s
		}
	}
	var newID int
	err := mgr.DB.Pool.QueryRow(ctx,
		`INSERT INTO bug_reports(account_id, nick, text, room_id, map, mode, client_build, user_agent, ping, fps, p2p_role, last_errors, extra)
		 VALUES($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12::jsonb, $13::jsonb) RETURNING id`,
		strconv.FormatInt(p.PlayerID, 10), p.Nickname, row.Text, roomIDArg, mapArg, modeArg,
		row.ClientBuild, row.UserAgent, row.Ping, row.FPS, row.P2PRole, lastErrsJSON, extraJSON).Scan(&newID)
	if err != nil {
		mgr.Logger.Printf("[bugReport] insert failed: %v", err)
		return bugErrFail, 0
	}
	stored = true
	return 0, newID
}

// SaveBugReport preserves the legacy helper signature used by /bug chat commands.
func SaveBugReport(ctx context.Context, mgr *Manager, p *shared.Account, category, message string) (bool, string) {
	meta := "{}"
	if category != "" {
		if b, err := json.Marshal(map[string]string{"source": category}); err == nil {
			meta = string(b)
		}
	}
	errCode, id := saveBugReportWire(ctx, mgr, p, message, meta)
	if errCode == bugErrLimit {
		return false, "Limite de reportes de bug por hora atingido."
	}
	if errCode != 0 {
		return false, "Falha ao salvar reporte de bug."
	}
	return true, fmt.Sprintf("Bug #%d registrado. Obrigado!", id)
}

func (c *GameClient) handleBugReport(r *pb.Reader) {
	p := c.Player
	if p == nil {
		return
	}
	ack := func(errCode uint32, id int) {
		c.sendPacket(pb.NewWriter(16).WriteH(9002).WriteD(errCode).WriteD(uint32(id)).Bytes())
	}
	tLen, err := r.ReadH()
	if err != nil || int(tLen) > bugMaxText {
		ack(bugErrFail, 0)
		return
	}
	text, err := r.ReadU(int(tLen) * 2)
	if err != nil {
		ack(bugErrFail, 0)
		return
	}
	meta := "{}"
	if r.Remaining() >= 2 {
		mLen, err := r.ReadH()
		if err != nil || int(mLen) > bugMaxMeta {
			ack(bugErrFail, 0)
			return
		}
		meta, err = r.ReadU(int(mLen) * 2)
		if err != nil {
			ack(bugErrFail, 0)
			return
		}
	}
	errCode, id := saveBugReportWire(c.Ctx(), c.Mgr, p, text, meta)
	ack(errCode, id)
}

func BugsSummary(ctx context.Context, mgr *Manager, limit int) []string {
	if limit < 1 {
		limit = 5
	}
	if limit > 20 {
		limit = 20
	}
	if mgr == nil || mgr.DB == nil || mgr.DB.Pool == nil {
		return []string{"No bug reports."}
	}
	rows, err := shared.QueryMaps(ctx, mgr.DB.Pool,
		`SELECT id, created_at, nick, text, room_id, map, client_build, ping, fps, p2p_role FROM bug_reports ORDER BY id DESC LIMIT $1`, limit)
	if err != nil || len(rows) == 0 {
		return []string{"No bug reports."}
	}
	out := []string{fmt.Sprintf("Bug reports (last %d):", len(rows))}
	for _, x := range rows {
		ts := ""
		if t, ok := x["created_at"].(time.Time); ok {
			ts = t.Format("02/01 15:04")
		}
		var metaParts []string
		if m := shared.AsStr(x["map"]); m != "" {
			metaParts = append(metaParts, "map "+m)
		}
		if x["room_id"] != nil {
			metaParts = append(metaParts, fmt.Sprintf("room %d", shared.AsInt(x["room_id"])))
		}
		if b := shared.AsStr(x["client_build"]); b != "" {
			metaParts = append(metaParts, "build "+b)
		}
		if x["ping"] != nil {
			metaParts = append(metaParts, fmt.Sprintf("ping %d", shared.AsInt(x["ping"])))
		}
		if x["fps"] != nil {
			metaParts = append(metaParts, fmt.Sprintf("fps %d", shared.AsInt(x["fps"])))
		}
		if r := shared.AsStr(x["p2p_role"]); r != "" {
			metaParts = append(metaParts, r)
		}
		metaStr := ""
		if len(metaParts) > 0 {
			metaStr = " [" + strings.Join(metaParts, " ") + "]"
		}
		txt := strings.Join(strings.Fields(shared.AsStr(x["text"])), " ")
		if len([]rune(txt)) > 160 {
			txt = string([]rune(txt)[:160])
		}
		out = append(out, fmt.Sprintf("#%d %s %s%s: %s",
			shared.AsInt(x["id"]), ts, shared.AsStr(x["nick"]), metaStr, txt))
	}
	return out
}

func PurgeOldBugReports(ctx context.Context, mgr *Manager) {
	if mgr == nil || mgr.DB == nil || mgr.DB.Pool == nil {
		return
	}
	_, _ = mgr.DB.Pool.Exec(ctx, `DELETE FROM bug_reports WHERE created_at < now() - make_interval(days => $1)`, bugRetentionDays)
}

func StartBugRetention(ctx context.Context, mgr *Manager) {
	PurgeOldBugReports(ctx, mgr)
	go func() {
		tk := time.NewTicker(24 * time.Hour)
		defer tk.Stop()
		for {
			select {
			case <-ctx.Done():
				return
			case <-tk.C:
				PurgeOldBugReports(ctx, mgr)
			}
		}
	}()
}
