package game

import (
	"fmt"
	"strings"

	"pb-go/internal/proto/pb"
	"pb-go/internal/shared"
)

func (c *GameClient) TryPlayerCommand(text string, chatType int) bool {
	if !strings.HasPrefix(text, "/") {
		return false
	}
	p := c.Player
	if p == nil {
		return false
	}
	parts := strings.Fields(text)
	if len(parts) == 0 {
		return false
	}
	cmd := strings.ToLower(parts[0])
	args := parts[1:]

	switch cmd {
	case "/ajuda", "/help":
		c.SendSystemChat("Comandos: /w <nick> <msg>, /r <msg>, /ping, /bug <desc>, /denunciar <nick> <motivo>, /votekick <nick>, /votelider <nick>, /sim, /nao")
		return true

	case "/bug":
		if len(args) == 0 {
			c.SendSystemChat("Uso: /bug <descricao do problema>")
			return true
		}
		_, msg := SaveBugReport(c.Ctx(), c.Mgr, p, "chat", strings.Join(args, " "))
		if msg != "" {
			c.SendSystemChat(msg)
		}
		return true

	case "/ping":
		rm := roomOf(p)
		if rm == nil {
			c.SendSystemChat("Disponivel apenas dentro de uma sala.")
			return true
		}
		rm.Mu.Lock()
		ms := PingOfLocked(rm, p.SlotID)
		rm.Mu.Unlock()
		if ms <= 0 {
			c.SendSystemChat("Ping atual: -- ms")
		} else {
			c.SendSystemChat(fmt.Sprintf("Seu ping na sala: %d ms", ms))
		}
		return true

	case "/w", "/whisper":
		if len(args) < 2 {
			c.SendSystemChat("Uso: /w <nick> <mensagem>")
			return true
		}
		target := c.Mgr.FindPlayerByNick(args[0])
		if target == nil || target.PlayerID == p.PlayerID {
			c.SendSystemChat("Jogador nao encontrado ou offline.")
			return true
		}
		msg := strings.Join(args[1:], " ")
		if c.Mgr.ChatFilter != nil {
			msg = c.Mgr.ChatFilter.FilterText(msg)
		}
		c.SendWhisperPacket(target, msg)
		return true

	case "/r", "/reply":
		if len(args) < 1 {
			c.SendSystemChat("Uso: /r <mensagem>")
			return true
		}
		if c.LastWhisperFrom == "" {
			c.SendSystemChat("Ninguem enviou sussurro recentemente.")
			return true
		}
		target := c.Mgr.FindPlayerByNick(c.LastWhisperFrom)
		if target == nil {
			c.SendSystemChat("Jogador offline.")
			return true
		}
		msg := strings.Join(args, " ")
		if c.Mgr.ChatFilter != nil {
			msg = c.Mgr.ChatFilter.FilterText(msg)
		}
		c.SendWhisperPacket(target, msg)
		return true

	case "/denunciar", "/report":
		if len(args) < 2 {
			c.SendSystemChat("Uso: /denunciar <nick> <motivo>")
			return true
		}
		target := c.Mgr.FindPlayerByNick(args[0])
		if target == nil {
			c.SendSystemChat("Jogador nao encontrado.")
			return true
		}
		res := SubmitReport(c.Ctx(), c.Mgr, p, target, strings.Join(args[1:], " "))
		c.SendSystemChat(res.Msg)
		return true

	case "/votekick":
		rm := roomOf(p)
		if rm == nil {
			c.SendSystemChat("Voce precisa estar em uma sala.")
			return true
		}
		if len(args) < 1 {
			c.SendSystemChat("Uso: /votekick <nick>")
			return true
		}
		target := ResolveRoomNick(rm, args[0])
		if target == nil {
			c.SendSystemChat("Jogador nao esta na sala.")
			return true
		}
		errCode := StartKickVote(c.Mgr, p, target.SlotID, 1, nil)
		if errCode != 0 {
			c.SendSystemChat("Nao foi possivel iniciar votekick agora.")
		}
		return true

	case "/votelider", "/voteldr":
		rm := roomOf(p)
		if rm == nil {
			c.SendSystemChat("Voce precisa estar em uma sala.")
			return true
		}
		if len(args) < 1 {
			c.SendSystemChat("Uso: /votelider <nick>")
			return true
		}
		target := ResolveRoomNick(rm, args[0])
		if target == nil {
			c.SendSystemChat("Jogador nao esta na sala.")
			return true
		}
		errCode := StartLeaderVote(c.Mgr, p, target.SlotID, nil)
		if errCode != 0 {
			c.SendSystemChat("Nao foi possivel iniciar votacao de lider agora.")
		}
		return true

	case "/sim", "/yes":
		rm := roomOf(p)
		if rm == nil {
			return true
		}
		rm.Mu.Lock()
		v := rm.ActiveVote
		rm.Mu.Unlock()
		if v == nil {
			c.SendSystemChat("Nenhuma votacao ativa.")
			return true
		}
		if v.Kind == VoteKick {
			CastKickVote(c.Mgr, p, true)
		} else {
			CastLeaderVote(c.Mgr, p, true)
		}
		return true

	case "/nao", "/no":
		rm := roomOf(p)
		if rm == nil {
			return true
		}
		rm.Mu.Lock()
		v := rm.ActiveVote
		rm.Mu.Unlock()
		if v == nil {
			c.SendSystemChat("Nenhuma votacao ativa.")
			return true
		}
		if v.Kind == VoteKick {
			CastKickVote(c.Mgr, p, false)
		} else {
			CastLeaderVote(c.Mgr, p, false)
		}
		return true

	default:
		_ = chatType
		return false
	}
}

func ResolveRoomNick(rm *RoomModel, query string) *shared.Account {
	if rm == nil || query == "" {
		return nil
	}
	q := strings.ToLower(strings.TrimSpace(query))
	for _, a := range rm.GetAllPlayers(-1, -1) {
		if strings.ToLower(a.Nickname) == q {
			return a
		}
	}
	return nil
}

func (c *GameClient) SendSystemChat(msg string) {
	if msg == "" || c.Session == nil {
		return
	}
	if rm := roomOf(c.Player); rm != nil {
		slot := -1
		if c.Player != nil {
			slot = c.Player.SlotID
		}
		c.Session.Send(RoomChatAck(5, slot, true, msg))
		return
	}
	c.Session.Send(LobbyChatAck(0, "Sistema", 5, true, msg))
}

func writeU16Z(w *pb.Writer, s string) {
	for _, r := range s {
		if r <= 0xFFFF {
			w.WriteH(uint16(r))
		} else {
			w.WriteH('?')
		}
	}
	w.WriteH(0)
}
