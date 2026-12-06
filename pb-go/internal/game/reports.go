package game

import (
	"context"
	"fmt"
	"strconv"
	"strings"
	"time"

	"pb-go/internal/auth"
	"pb-go/internal/proto/pb"
	"pb-go/internal/shared"
)

const (
	reportErrNoTickets = uint32(0x80001e68)
	reportErrRank      = uint32(0x80001e69)
	reportErrFail      = uint32(0x80000000)
	reportErrDuplicate = uint32(0x80001e6a)

	reportTypeHack = 2
	reportTypeChat = 4

	autoMuteReporters = 3
	autoMuteMinutes   = 30
)

type ReportKinds struct {
	Chat bool
	Hack bool
}

func kindsOfWire(w int) (ReportKinds, bool) {
	switch w {
	case 0:
		return ReportKinds{Chat: true}, true
	case 1:
		return ReportKinds{Hack: true}, true
	case 2, 4, 6:
		return ReportKinds{Chat: (w & 4) != 0, Hack: (w & 2) != 0}, true
	default:
		return ReportKinds{}, false
	}
}

func dbReportType(k ReportKinds) int {
	out := 0
	if k.Hack {
		out |= reportTypeHack
	}
	if k.Chat {
		out |= reportTypeChat
	}
	return out
}

func reportSince24h(now time.Time) int64 {
	return shared.NowNum64(now.Add(-24*time.Hour), "yyMMddHHmm")
}

func reportLowRank(mgr *Manager, p *shared.Account) bool {
	minR := 3
	if mgr != nil && mgr.Cfg != nil && mgr.Cfg.ReportMinRank > 0 {
		minR = mgr.Cfg.ReportMinRank
	}
	return p.GetRank() < minR && !p.IsGM()
}

func TicketsLeft(mgr *Manager, p *shared.Account, nowMs int64) int {
	if p == nil || mgr == nil {
		return 0
	}
	maxT := 3
	if mgr.Cfg != nil && mgr.Cfg.ReportTickets > 0 {
		maxT = mgr.Cfg.ReportTickets
	}
	if mgr.DB == nil || mgr.DB.Pool == nil {
		rem := maxT - p.Report.TicketCount
		if rem < 0 {
			return 0
		}
		return rem
	}
	loc := time.UTC
	if mgr.Cfg != nil && mgr.Cfg.Loc != nil {
		loc = mgr.Cfg.Loc
	}
	since := reportSince24h(time.UnixMilli(nowMs).In(loc))
	row, err := shared.QueryOneMap(mgr.Ctx, mgr.DB.Pool,
		`SELECT count(*) AS n FROM base_report_history WHERE sender_id=$1 AND date >= $2`,
		strconv.FormatInt(p.PlayerID, 10), since)
	if err != nil {
		return maxT
	}
	used := shared.AsInt(row["n"])
	left := maxT - used
	if left < 0 {
		left = 0
	}
	if p.Report != nil && p.Report.TicketCount != left {
		p.Report.TicketCount = left
		_, _ = mgr.DB.Pool.Exec(mgr.Ctx, `UPDATE player_reports SET ticket_count=$1 WHERE owner_id=$2`, left, strconv.FormatInt(p.PlayerID, 10))
	}
	return left
}

func IsMuted(mgr *Manager, p *shared.Account, nowMs int64) int64 {
	if p == nil || mgr == nil {
		return 0
	}
	mgr.mu.RLock()
	until := mgr.mutes[p.PlayerID]
	mgr.mu.RUnlock()
	if until > nowMs {
		return (until - nowMs + 999) / 1000
	}
	if mgr.DB != nil && mgr.DB.Pool != nil {
		row, err := shared.QueryOneMap(mgr.Ctx, mgr.DB.Pool,
			`SELECT expire_date FROM base_ban_history WHERE (owner_id=$1 OR player_id=$1) AND type='MUTE' AND expire_date > $2 ORDER BY object_id DESC LIMIT 1`,
			strconv.FormatInt(p.PlayerID, 10), time.UnixMilli(nowMs))
		if err == nil && row != nil {
			if t, ok := row["expire_date"].(time.Time); ok {
				ms := t.UnixMilli() - nowMs
				if ms > 0 {
					return (ms + 999) / 1000
				}
			}
			return 60
		}
	}
	return 0
}

func ApplyMute(ctx context.Context, mgr *Manager, p *shared.Account, mins int, byGM int64, nowMs int64) int64 {
	return ApplyMuteWithReason(ctx, mgr, p, mins, fmt.Sprintf("GM :mute by %d", byGM), nowMs)
}

func ApplyMuteWithReason(ctx context.Context, mgr *Manager, p *shared.Account, mins int, reason string, nowMs int64) int64 {
	if p == nil || mgr == nil {
		return 0
	}
	if mins <= 0 {
		mgr.mu.Lock()
		if mgr.mutes != nil {
			delete(mgr.mutes, p.PlayerID)
		}
		mgr.mu.Unlock()
		if mgr.DB != nil && mgr.DB.Pool != nil {
			_, _ = mgr.DB.Pool.Exec(ctx,
				`UPDATE base_ban_history SET expire_date=$2 WHERE (owner_id=$1 OR player_id=$1) AND type='MUTE' AND expire_date > $2`,
				strconv.FormatInt(p.PlayerID, 10), time.UnixMilli(nowMs))
		}
		return 0
	}
	until := nowMs + int64(mins)*60*1000
	mgr.mu.Lock()
	if mgr.mutes == nil {
		mgr.mutes = make(map[int64]int64)
	}
	mgr.mutes[p.PlayerID] = until
	mgr.mu.Unlock()
	var oid int64 = until
	if mgr.DB != nil && mgr.DB.Pool != nil {
		if len(reason) > 255 {
			reason = reason[:255]
		}
		_ = mgr.DB.Pool.QueryRow(ctx,
			`INSERT INTO base_ban_history(owner_id, player_id, type, value, reason, start_date, expire_date) VALUES($1, $1, 'MUTE', $2, $3, $4, $5) RETURNING object_id`,
			strconv.FormatInt(p.PlayerID, 10), strconv.FormatInt(p.PlayerID, 10), reason, time.UnixMilli(nowMs), time.UnixMilli(until)).Scan(&oid)
	}
	return oid
}

type SubmitReportResult struct {
	OK   bool
	Err  uint32
	Msg  string
	Left int
}

func SubmitReport(ctx context.Context, mgr *Manager, reporter, target *shared.Account, reason string) SubmitReportResult {
	return submitReportInternal(ctx, mgr, reporter, target, ReportKinds{Chat: true}, reason)
}

func submitReportInternal(ctx context.Context, mgr *Manager, reporter, target *shared.Account, kinds ReportKinds, detailRaw string) SubmitReportResult {
	if !kinds.Chat && !kinds.Hack {
		return SubmitReportResult{Err: reportErrFail, Msg: "Tipo de denuncia invalido."}
	}
	if reporter == nil || target == nil {
		return SubmitReportResult{Err: reportErrFail, Msg: "Jogador nao encontrado."}
	}
	if reportLowRank(mgr, reporter) {
		return SubmitReportResult{Err: reportErrRank, Msg: "Rank insuficiente para denunciar."}
	}
	now := mgr.Cfg.Now()
	left := TicketsLeft(mgr, reporter, now.UnixMilli())
	if left <= 0 {
		return SubmitReportResult{Err: reportErrNoTickets, Left: 0, Msg: "Seus tickets de denuncia acabaram."}
	}
	if reporter.PlayerID == target.PlayerID || target.IsGM() {
		return SubmitReportResult{OK: true, Err: 0, Left: left, Msg: "Denuncia ignorada."}
	}
	rm := roomOf(reporter)
	pair := fmt.Sprintf("%d:%d", reporter.PlayerID, target.PlayerID)
	if rm != nil {
		rm.Mu.Lock()
		if rm.Reported == nil {
			rm.Reported = make(map[string]bool)
		}
		dup := rm.Reported[pair]
		rm.Mu.Unlock()
		if dup {
			return SubmitReportResult{Err: reportErrDuplicate, Left: left, Msg: "Voce ja denunciou este jogador nesta partida."}
		}
	} else if mgr.DB != nil && mgr.DB.Pool != nil {
		d, _ := shared.QueryOneMap(ctx, mgr.DB.Pool,
			`SELECT 1 FROM base_report_history WHERE sender_id=$1 AND owner_id=$2 AND date >= $3 LIMIT 1`,
			strconv.FormatInt(reporter.PlayerID, 10), strconv.FormatInt(target.PlayerID, 10), reportSince24h(now))
		if d != nil {
			return SubmitReportResult{Err: reportErrDuplicate, Left: left, Msg: "Voce ja denunciou este jogador hoje."}
		}
	}

	detail := strings.TrimSpace(CleanChatText(detailRaw))
	if len(detail) > 255 {
		detail = detail[:255]
	}
	targetNick := target.Nickname
	if len(targetNick) > 32 {
		targetNick = targetNick[:32]
	}
	senderNick := reporter.Nickname
	if len(senderNick) > 32 {
		senderNick = senderNick[:32]
	}
	if mgr.DB != nil && mgr.DB.Pool != nil {
		_, err := mgr.DB.Pool.Exec(ctx,
			`INSERT INTO base_report_history(date, owner_id, owner_nick, sender_id, sender_nick, type, message) VALUES($1, $2, $3, $4, $5, $6, $7)`,
			shared.NowNum64(now, "yyMMddHHmm"), strconv.FormatInt(target.PlayerID, 10), targetNick, strconv.FormatInt(reporter.PlayerID, 10), senderNick, dbReportType(kinds), detail)
		if err != nil {
			return SubmitReportResult{Err: reportErrFail, Left: left, Msg: "Falha ao registrar denuncia."}
		}
		_, _ = mgr.DB.Pool.Exec(ctx, `UPDATE player_reports SET ticket_count=$1 WHERE owner_id=$2`, left-1, strconv.FormatInt(reporter.PlayerID, 10))
		_, _ = mgr.DB.Pool.Exec(ctx, `UPDATE player_reports SET reported_count=reported_count+1 WHERE owner_id=$1`, strconv.FormatInt(target.PlayerID, 10))
	}
	if rm != nil {
		rm.Mu.Lock()
		if rm.Reported == nil {
			rm.Reported = make(map[string]bool)
		}
		rm.Reported[pair] = true
		rm.Mu.Unlock()
	}
	if reporter.Report != nil {
		reporter.Report.TicketCount = left - 1
	}
	if target.Report != nil {
		target.Report.ReportedCount++
	}
	notifyGMsOfReport(mgr, reporter, target, kinds, detail, rm)
	if kinds.Chat {
		maybeAutoMuteTarget(ctx, mgr, target, now)
	}
	return SubmitReportResult{OK: true, Err: 0, Left: left - 1, Msg: fmt.Sprintf("Denuncia contra %s registrada. Tickets restantes: %d.", target.Nickname, left-1)}
}

func notifyGMsOfReport(mgr *Manager, reporter, target *shared.Account, kinds ReportKinds, detail string, rm *RoomModel) {
	if mgr == nil {
		return
	}
	var tags []string
	if kinds.Chat {
		tags = append(tags, "chat")
	}
	if kinds.Hack {
		tags = append(tags, "hack")
	}
	hdr := fmt.Sprintf("[DENUNCIA] %s -> %s (%s)", reporter.Nickname, target.Nickname, strings.Join(tags, "+"))
	if detail != "" {
		hdr += ": " + detail
	}
	lines := []string{hdr}
	if rm != nil {
		rm.Mu.Lock()
		ring := RingLines(rm, 12)
		rm.Mu.Unlock()
		for _, l := range ring {
			mark := "  "
			if l.Nick == target.Nickname {
				mark = ">>"
			}
			ts := time.UnixMilli(l.T).Format("15:04:05")
			lines = append(lines, fmt.Sprintf("  %s %s %s: %s", ts, mark, l.Nick, l.Text))
		}
	}
	mgr.mu.RLock()
	var gms []*shared.Account
	for _, cl := range mgr.clients {
		if cl != nil && cl.Player != nil && cl.Player.IsGM() {
			gms = append(gms, cl.Player)
		}
	}
	mgr.mu.RUnlock()
	for _, g := range gms {
		for _, line := range lines {
			mgr.SendAccount(g, LobbyChatAck(0, "Server", 5, false, line))
		}
	}
}

func maybeAutoMuteTarget(ctx context.Context, mgr *Manager, target *shared.Account, now time.Time) {
	if mgr == nil || mgr.DB == nil || mgr.DB.Pool == nil || target == nil {
		return
	}
	row, err := shared.QueryOneMap(ctx, mgr.DB.Pool,
		`SELECT count(DISTINCT sender_id) AS n FROM base_report_history WHERE owner_id=$1 AND (type & $2) = $2 AND date >= $3`,
		strconv.FormatInt(target.PlayerID, 10), reportTypeChat, reportSince24h(now))
	if err != nil || shared.AsInt(row["n"]) < autoMuteReporters || IsMuted(mgr, target, now.UnixMilli()) > 0 {
		return
	}
	ApplyMuteWithReason(ctx, mgr, target, autoMuteMinutes, fmt.Sprintf("Auto: %d chat reports in 24 h", autoMuteReporters), now.UnixMilli())
	mgr.SendAccount(target, LobbyChatAck(0, "Server", 5, false, fmt.Sprintf("Você foi silenciado por %d minutos após denúncias de chat de vários jogadores.", autoMuteMinutes)))
	notice := LobbyChatAck(0, "Server", 5, false, fmt.Sprintf("[DENUNCIA] %s silenciado %d min (%d denunciantes de chat em 24 h).", target.Nickname, autoMuteMinutes, autoMuteReporters))
	mgr.mu.RLock()
	for _, cl := range mgr.clients {
		if cl != nil && cl.Player != nil && cl.Player.IsGM() {
			cl.Session.Send(notice)
		}
	}
	mgr.mu.RUnlock()
}

func (c *GameClient) handleReportTicketReq() {
	p := c.Player
	if p == nil {
		return
	}
	var errCode uint32
	if reportLowRank(c.Mgr, p) {
		errCode = reportErrRank
	}
	can := uint8(0)
	if errCode == 0 && TicketsLeft(c.Mgr, p, c.Mgr.Cfg.Now().UnixMilli()) > 0 {
		can = 1
	}
	c.sendPacket(pb.NewWriter(16).WriteH(3853).WriteH(0).WriteC(can).WriteD(errCode).Bytes())
}

func (c *GameClient) handleReportSubmit(r *pb.Reader) {
	nLen, _ := r.ReadC()
	detail, _ := r.ReadU(int(nLen) * 2)
	wire, _ := r.ReadC()
	mLen, _ := r.ReadC()
	nick, _ := r.ReadU(int(mLen) * 2)
	p := c.Player
	if p == nil {
		return
	}
	ack := func(errCode uint32) {
		c.sendPacket(pb.NewWriter(16).WriteH(3851).WriteH(0).WriteD(errCode).Bytes())
	}
	kinds, ok := kindsOfWire(int(wire))
	if !ok || strings.TrimSpace(nick) == "" || p.Nickname == "" {
		ack(reportErrFail)
		return
	}
	_, target, found := c.Mgr.findRealAccountByNick(c.Ctx(), strings.TrimSpace(nick))
	if !found || target == nil {
		ack(reportErrFail)
		return
	}
	res := submitReportInternal(c.Ctx(), c.Mgr, p, target, kinds, detail)
	ack(res.Err)
}

func ReportsSummary(ctx context.Context, mgr *Manager, nick string, limit int) []string {
	if limit <= 0 {
		limit = 10
	}
	if mgr == nil || mgr.DB == nil || mgr.DB.Pool == nil {
		return []string{"Sem denuncias recentes."}
	}
	var rows []map[string]any
	var err error
	if strings.TrimSpace(nick) != "" {
		rows, err = shared.QueryMaps(ctx, mgr.DB.Pool,
			`SELECT * FROM base_report_history WHERE lower(owner_nick)=lower($1) OR lower(sender_nick)=lower($1) ORDER BY object_id DESC LIMIT $2`,
			strings.TrimSpace(nick), limit)
	} else {
		rows, err = shared.QueryMaps(ctx, mgr.DB.Pool,
			`SELECT * FROM base_report_history ORDER BY object_id DESC LIMIT $1`, limit)
	}
	if err != nil || len(rows) == 0 {
		if strings.TrimSpace(nick) != "" {
			return []string{fmt.Sprintf("No reports for '%s'.", nick)}
		}
		return []string{"No reports."}
	}
	header := fmt.Sprintf("Reports (last %d):", len(rows))
	if strings.TrimSpace(nick) != "" {
		header = fmt.Sprintf("Reports of '%s' (last %d):", nick, len(rows))
	}
	out := []string{header}
	for _, r := range rows {
		tp := shared.AsInt(r["type"])
		var kinds []string
		if (tp & reportTypeChat) != 0 {
			kinds = append(kinds, "chat")
		}
		if (tp & reportTypeHack) != 0 {
			kinds = append(kinds, "hack")
		}
		kindStr := strings.Join(kinds, "+")
		if kindStr == "" {
			kindStr = "?"
		}
		dtStr := fmt.Sprintf("%d", shared.AsInt64(r["date"]))
		loc := time.UTC
		if mgr.Cfg != nil && mgr.Cfg.Loc != nil {
			loc = mgr.Cfg.Loc
		}
		if t := shared.ConvertDate(dtStr, loc); !t.IsZero() {
			dtStr = t.Format("02/01 15:04")
		}
		out = append(out, fmt.Sprintf("#%d %s %s <- %s [%s] %s",
			shared.AsInt64(r["object_id"]), dtStr, shared.AsStr(r["owner_nick"]), shared.AsStr(r["sender_nick"]), kindStr, shared.AsStr(r["message"])))
	}
	_ = auth.PointCashAck
	return out
}

