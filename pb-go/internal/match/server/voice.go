package server

import (
	"encoding/json"
	"net"
	"net/http"
	"strconv"
	"sync"
	"sync/atomic"
	"time"

	"github.com/gorilla/websocket"

	"pb-go/internal/ticket"
)

const (
	voiceHeaderBytes   = 10
	maxVoiceFrameBytes = 1024
	voiceVersionMask   = 0xF0
	voiceVersion1      = 0x10
	voiceFlagAll       = 0x01
	voiceFlagEnd       = 0x02
	voiceSendQueueCap  = 12
	voiceMaxBurst      = 16.0
	voiceRatePerSec    = 65.0
	voiceWriteWait     = 3 * time.Second
)

type voicePeer struct {
	roomKey  string
	slot     int
	ws       *websocket.Conn
	sendCh   chan []byte
	ctrlCh   chan []byte
	done     chan struct{}
	doneOnce sync.Once
	closed   atomic.Bool
}

func (p *voicePeer) shutdown() {
	p.closed.Store(true)
	p.doneOnce.Do(func() {
		close(p.done)
	})
}

func (p *voicePeer) closeWithCode(code int, reason string) {
	if !p.closed.CompareAndSwap(false, true) {
		return
	}
	p.doneOnce.Do(func() {
		close(p.done)
	})
	_ = p.ws.WriteControl(websocket.CloseMessage, websocket.FormatCloseMessage(code, reason), time.Now().Add(time.Second))
	_ = p.ws.Close()
}

func (p *voicePeer) writePump() {
	ticker := time.NewTicker(pingPeriod)
	defer ticker.Stop()

	writeMsg := func(msgType int, payload []byte) bool {
		if p.closed.Load() {
			return false
		}
		_ = p.ws.SetWriteDeadline(time.Now().Add(voiceWriteWait))
		if err := p.ws.WriteMessage(msgType, payload); err != nil {
			p.closeWithCode(websocket.CloseGoingAway, "write error")
			return false
		}
		return true
	}

	for {
		select {
		case <-p.done:
			return
		case ctrl := <-p.ctrlCh:
			if !writeMsg(websocket.TextMessage, ctrl) {
				return
			}
		case frame := <-p.sendCh:
			if !writeMsg(websocket.BinaryMessage, frame) {
				return
			}
		case <-ticker.C:
			if p.closed.Load() {
				return
			}
			_ = p.ws.SetWriteDeadline(time.Now().Add(voiceWriteWait))
			if err := p.ws.WriteMessage(websocket.PingMessage, nil); err != nil {
				p.closeWithCode(websocket.CloseGoingAway, "ping error")
				return
			}
		}
	}
}

func (s *Server) broadcastVoice(roomKey string, sender *voicePeer, frame []byte) {
	all := (frame[0] & voiceFlagAll) != 0
	senderTeam := sender.slot & 1

	s.voiceMu.RLock()
	room := s.voiceRooms[roomKey]
	for slot, peer := range room {
		if peer == nil || peer == sender || slot == sender.slot || peer.closed.Load() {
			continue
		}
		if !all && (slot&1) != senderTeam {
			continue
		}
		select {
		case peer.sendCh <- frame:
		default:
			// Slow consumer: drop newest voice frame so senders and gameplay never stall.
		}
	}
	s.voiceMu.RUnlock()
}

func (s *Server) handleVoiceWS(w http.ResponseWriter, r *http.Request) {
	q := r.URL.Query()
	roomKey := q.Get("room")
	slotStr := q.Get("slot")
	slot, err := strconv.Atoi(slotStr)
	if !roomKeyRe.MatchString(roomKey) || err != nil || slot < 0 || slot > 17 {
		http.Error(w, "bad room or slot", http.StatusBadRequest)
		return
	}

	ws, err := s.upgrader.Upgrade(w, r, nil)
	if err != nil {
		return
	}
	if tc, ok := ws.UnderlyingConn().(*net.TCPConn); ok {
		_ = tc.SetNoDelay(true)
	}
	ws.SetReadLimit(maxVoiceFrameBytes + 64)
	_ = ws.SetReadDeadline(time.Now().Add(authTimeout))

	msgType, rawAuth, err := ws.ReadMessage()
	if err != nil || msgType != websocket.TextMessage {
		closeWS(ws, 4005, "NO_TICKET")
		return
	}
	var authMsg struct {
		T      string `json:"t"`
		Ticket string `json:"ticket"`
	}
	if err := json.Unmarshal(rawAuth, &authMsg); err != nil || authMsg.T != "auth" {
		closeWS(ws, 4005, "BAD_TICKET")
		return
	}
	st, err := ticket.ReadSignalTicket(s.ticketSecret, authMsg.Ticket, time.Now())
	if err != nil || st.Key != roomKey || st.Slot != slot {
		closeWS(ws, 4005, "BAD_TICKET")
		return
	}

	vp := &voicePeer{
		roomKey: roomKey,
		slot:    slot,
		ws:      ws,
		sendCh:  make(chan []byte, voiceSendQueueCap),
		ctrlCh:  make(chan []byte, 4),
		done:    make(chan struct{}),
	}

	var replaced *voicePeer
	s.voiceMu.Lock()
	if s.voiceRooms == nil {
		s.voiceRooms = make(map[string]map[int]*voicePeer)
	}
	rm := s.voiceRooms[roomKey]
	if rm == nil {
		rm = make(map[int]*voicePeer)
		s.voiceRooms[roomKey] = rm
	}
	if old := rm[slot]; old != nil {
		replaced = old
	}
	rm[slot] = vp
	s.voiceMu.Unlock()

	if replaced != nil {
		go replaced.closeWithCode(4001, "replaced")
	}

	_ = ws.SetReadDeadline(time.Now().Add(pongWait))
	ws.SetPongHandler(func(string) error {
		_ = ws.SetReadDeadline(time.Now().Add(pongWait))
		return nil
	})

	readyBytes, _ := json.Marshal(map[string]any{
		"t":    "ready",
		"mode": "voice",
		"slot": slot,
	})
	_ = ws.SetWriteDeadline(time.Now().Add(voiceWriteWait))
	if err := ws.WriteMessage(websocket.TextMessage, readyBytes); err != nil {
		s.voiceMu.Lock()
		if rm := s.voiceRooms[roomKey]; rm != nil && rm[slot] == vp {
			delete(rm, slot)
			if len(rm) == 0 {
				delete(s.voiceRooms, roomKey)
			}
		}
		s.voiceMu.Unlock()
		_ = ws.Close()
		return
	}

	go vp.writePump()

	defer func() {
		vp.shutdown()
		_ = ws.Close()

		var remaining []*voicePeer
		s.voiceMu.Lock()
		if rm := s.voiceRooms[roomKey]; rm != nil {
			if rm[slot] == vp {
				delete(rm, slot)
			}
			if len(rm) == 0 {
				delete(s.voiceRooms, roomKey)
			} else {
				remaining = make([]*voicePeer, 0, len(rm))
				for _, peer := range rm {
					if peer != nil && !peer.closed.Load() {
						remaining = append(remaining, peer)
					}
				}
			}
		}
		s.voiceMu.Unlock()

		if len(remaining) > 0 {
			endFrame := make([]byte, voiceHeaderBytes)
			endFrame[0] = voiceVersion1 | voiceFlagAll | voiceFlagEnd
			endFrame[1] = byte(slot)
			endFrame[7] = 1
			for _, peer := range remaining {
				select {
				case peer.sendCh <- endFrame:
				default:
				}
			}
		}
	}()

	tokens := voiceMaxBurst
	lastRefill := time.Now()

	for {
		mt, data, err := ws.ReadMessage()
		if err != nil {
			return
		}
		now := time.Now()
		_ = ws.SetReadDeadline(now.Add(pongWait))

		if mt == websocket.TextMessage {
			var tm struct {
				T  string  `json:"t"`
				T0 float64 `json:"t0"`
			}
			if json.Unmarshal(data, &tm) == nil && tm.T == "ping" {
				pong := make([]byte, 0, 48)
				pong = append(pong, `{"t":"pong","t0":`...)
				pong = strconv.AppendFloat(pong, tm.T0, 'f', -1, 64)
				pong = append(pong, '}')
				select {
				case vp.ctrlCh <- pong:
				default:
				}
			}
			continue
		}

		if mt != websocket.BinaryMessage || len(data) < voiceHeaderBytes || len(data) > maxVoiceFrameBytes {
			continue
		}
		if (data[0] & voiceVersionMask) != voiceVersion1 {
			continue
		}

		elapsed := now.Sub(lastRefill).Seconds()
		if elapsed > 0 {
			tokens += elapsed * voiceRatePerSec
			if tokens > voiceMaxBurst {
				tokens = voiceMaxBurst
			}
			lastRefill = now
		}
		isEnd := (data[0] & voiceFlagEnd) != 0
		if !isEnd {
			if tokens < 1.0 {
				continue
			}
			tokens -= 1.0
		}

		frame := make([]byte, len(data))
		copy(frame, data)
		frame[1] = byte(slot) // Enforce authenticated slot on relay.

		s.broadcastVoice(roomKey, vp, frame)
	}
}
