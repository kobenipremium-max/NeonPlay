package pb

import (
	"bytes"
	"crypto/rand"
	"crypto/rsa"
	"encoding/binary"
	"encoding/json"
	"fmt"
	"math/big"
	mrand "math/rand"
	"net"
	"sync"
	"sync/atomic"
	"time"

	"github.com/gorilla/websocket"
)

const (
	MaxFramesPerChunk = 32
	crypto0           = 29890
	crypto2           = 1360
)

type SessionHandler interface {
	OnPacket(sess *Session, opcode uint16, r *Reader, raw []byte)
	OnText(sess *Session, text []byte)
	OnClose(sess *Session, destroy bool)
	KeepIdle(sess *Session) bool
}

type SessionConfig struct {
	SessionID      uint32
	RemoteIP       string
	FirstPacketIDs []uint16 // nil = Game rule (any non-zero opcode); non-nil = Auth rule
	PktBurst       float64
	PktPerSec      float64
	IdleKickMin    int
	Logger         func(string)
}

type bucket struct {
	tokens float64
	burst  float64
	rate   float64
	last   time.Time
}

func newBucket(burst, rate float64) *bucket {
	if burst <= 0 {
		burst = 60
	}
	if rate <= 0 {
		rate = 30
	}
	return &bucket{tokens: burst, burst: burst, rate: rate, last: time.Now()}
}

func (b *bucket) take() bool {
	now := time.Now()
	b.tokens += now.Sub(b.last).Seconds() * b.rate
	if b.tokens > b.burst {
		b.tokens = b.burst
	}
	b.last = now
	if b.tokens < 1 {
		return false
	}
	b.tokens--
	return true
}

type wsOut struct {
	msgType int
	data    []byte
}

type Session struct {
	SessionID   uint32
	SessionSeed int
	IP          string
	ClientKey   [16]byte
	ServerKey   [16]byte
	FirstPktID  uint16

	cfg          SessionConfig
	handler      SessionHandler
	nextSeed     int
	decoder      FrameDecoder
	rate         *bucket
	lastActivity atomic.Int64
	lastInput    atomic.Int64
	closed       atomic.Bool
	destroyFlag  atomic.Bool
	closeOnce    sync.Once

	ws    *websocket.Conn
	conn  net.Conn
	outCh chan wsOut
}

var (
	baseRSAOnce     sync.Once
	baseRSAModulus  []byte
	baseRSAExponent []byte
	baseRSAErr      error
)

func GenerateSessionKeys(sessionID uint32) (modulus, exponent []byte, err error) {
	baseRSAOnce.Do(func() {
		priv, genErr := rsa.GenerateKey(rand.Reader, crypto2)
		if genErr != nil {
			baseRSAErr = genErr
			return
		}
		baseRSAModulus = priv.N.Bytes()
		baseRSAExponent = big.NewInt(int64(priv.E)).Bytes()
	})
	if baseRSAErr != nil {
		return nil, nil, baseRSAErr
	}
	modulus = make([]byte, len(baseRSAModulus))
	copy(modulus, baseRSAModulus)
	exponent = make([]byte, len(baseRSAExponent))
	copy(exponent, baseRSAExponent)
	if len(modulus) >= 4 {
		binary.LittleEndian.PutUint32(modulus[:4], uint32(int32(sessionID)+crypto0))
	}
	return modulus, exponent, nil
}

func WriteConnectAck(sessionID uint32, sessionSeed int, modulus, exponent []byte) []byte {
	return NewWriter(64+len(modulus)+len(exponent)).
		WriteH(2306).WriteH(0).WriteC(11).Zeros(11).
		WriteH(uint16(len(modulus)+len(exponent)+2)).WriteH(uint16(len(modulus))).
		WriteB(modulus).WriteB(exponent).
		WriteC(118).WriteH(0).WriteH(uint16(sessionSeed)).WriteD(sessionID & 0xffff).
		Bytes()
}

func newBaseSession(cfg SessionConfig, handler SessionHandler) *Session {
	sid := int(cfg.SessionID)
	span := 0x7fff - sid
	if span < 1 {
		span = 1
	}
	seed := sid + mrand.Intn(span)
	nowMs := time.Now().UnixMilli()
	s := &Session{
		SessionID:   cfg.SessionID,
		SessionSeed: seed,
		IP:          cfg.RemoteIP,
		cfg:         cfg,
		handler:     handler,
		nextSeed:    seed,
		rate:        newBucket(cfg.PktBurst, cfg.PktPerSec),
		outCh:       make(chan wsOut, 128),
	}
	s.lastActivity.Store(nowMs)
	s.lastInput.Store(nowMs)
	return s
}

func ServeWebSocket(ws *websocket.Conn, cfg SessionConfig, handler SessionHandler) {
	s := newBaseSession(cfg, handler)
	s.ws = ws
	s.run(func() error {
		for {
			mt, data, err := ws.ReadMessage()
			if err != nil {
				return err
			}
			if mt == websocket.TextMessage {
				if handleFastTextPing(s, data) {
					continue
				}
				if handler != nil {
					handler.OnText(s, data)
				}
				continue
			}
			if mt == websocket.BinaryMessage {
				s.onChunk(data)
			}
		}
	})
}

func handleFastTextPing(s *Session, data []byte) bool {
	if !bytes.Contains(data, []byte(`"ping"`)) {
		return false
	}
	var msg struct {
		T  string  `json:"t"`
		T0 float64 `json:"t0"`
	}
	if err := json.Unmarshal(data, &msg); err != nil || msg.T != "ping" {
		return false
	}
	s.lastActivity.Store(time.Now().UnixMilli())
	s.SendText(struct {
		T  string  `json:"t"`
		T0 float64 `json:"t0"`
	}{T: "pong", T0: msg.T0})
	return true
}

func ServeTCP(conn net.Conn, cfg SessionConfig, handler SessionHandler) {
	if tc, ok := conn.(*net.TCPConn); ok {
		_ = tc.SetNoDelay(true)
	}
	s := newBaseSession(cfg, handler)
	s.conn = conn
	s.run(func() error {
		buf := make([]byte, 8192)
		for {
			n, err := conn.Read(buf)
			if n > 0 {
				s.onChunk(buf[:n])
			}
			if err != nil {
				return err
			}
		}
	})
}

func (s *Session) run(readLoop func() error) {
	mod, exp, err := GenerateSessionKeys(s.SessionID)
	if err != nil {
		s.Close(true)
		return
	}
	if len(mod) >= 32 {
		copy(s.ServerKey[:], mod[:16])
		copy(s.ClientKey[:], mod[16:32])
	}
	go s.writeLoop()
	s.Send(WriteConnectAck(s.SessionID, s.SessionSeed, mod, exp))

	stopTimers := make(chan struct{})
	defer close(stopTimers)
	go s.idleWatcher(stopTimers)

	_ = readLoop()
	s.Close(true)
}

func (s *Session) idleWatcher(stop <-chan struct{}) {
	tFirst := time.NewTimer(10 * time.Second)
	defer tFirst.Stop()
	tIdle := time.NewTicker(10 * time.Second)
	defer tIdle.Stop()
	for {
		select {
		case <-stop:
			return
		case <-tFirst.C:
			if s.FirstPktID == 0 && !s.closed.Load() {
				s.Close(true)
				return
			}
		case <-tIdle.C:
			if s.closed.Load() {
				return
			}
			nowMs := time.Now().UnixMilli()
			if s.cfg.IdleKickMin > 0 && nowMs-s.lastInput.Load() >= int64(s.cfg.IdleKickMin)*60000 {
				if s.handler != nil && s.handler.KeepIdle(s) {
					s.lastInput.Store(nowMs)
				} else {
					s.Close(true)
					return
				}
			}
			if nowMs-s.lastActivity.Load() >= 600000 {
				if s.handler != nil && s.handler.KeepIdle(s) {
					s.lastActivity.Store(nowMs - 300000)
				} else {
					s.Close(true)
					return
				}
			}
		}
	}
}

func (s *Session) writeLoop() {
	for msg := range s.outCh {
		if s.closed.Load() {
			return
		}
		if s.ws != nil {
			_ = s.ws.SetWriteDeadline(time.Now().Add(10 * time.Second))
			if err := s.ws.WriteMessage(msg.msgType, msg.data); err != nil {
				s.Close(true)
				return
			}
		} else if s.conn != nil && msg.msgType == websocket.BinaryMessage {
			_ = s.conn.SetWriteDeadline(time.Now().Add(10 * time.Second))
			if _, err := s.conn.Write(msg.data); err != nil {
				s.Close(true)
				return
			}
		}
	}
}

func (s *Session) Send(payload []byte) {
	if s.closed.Load() || len(payload) == 0 {
		return
	}
	wire := make([]byte, 2+len(payload)+5)
	binary.LittleEndian.PutUint16(wire[0:2], uint16(len(payload)+2))
	copy(wire[2:], payload)
	select {
	case s.outCh <- wsOut{msgType: websocket.BinaryMessage, data: wire}:
	default:
	}
}

func (s *Session) SendText(v any) {
	if s.closed.Load() || s.ws == nil {
		return
	}
	b, err := json.Marshal(v)
	if err != nil {
		return
	}
	select {
	case s.outCh <- wsOut{msgType: websocket.TextMessage, data: b}:
	default:
	}
}

func (s *Session) Close(destroy bool) {
	s.closeOnce.Do(func() {
		s.destroyFlag.Store(destroy)
		s.closed.Store(true)
		close(s.outCh)
		if s.ws != nil {
			_ = s.ws.Close()
		}
		if s.conn != nil {
			_ = s.conn.Close()
		}
		if s.handler != nil {
			s.handler.OnClose(s, destroy)
		}
	})
}

func (s *Session) IsClosed() bool { return s.closed.Load() }

func (s *Session) Log(msg string) {
	if s.cfg.Logger != nil {
		s.cfg.Logger(msg)
	}
}

func (s *Session) onChunk(chunk []byte) {
	if s.closed.Load() {
		return
	}
	frames := s.decoder.Push(chunk)
	if len(frames) > MaxFramesPerChunk {
		s.Log(fmt.Sprintf("session %d: %d frames in one chunk (max %d), dropped", s.SessionID, len(frames), MaxFramesPerChunk))
		s.Close(true)
		return
	}
	for _, f := range frames {
		if s.closed.Load() {
			return
		}
		if !s.rate.take() {
			s.Log(fmt.Sprintf("session %d: packet rate exceeded, dropped", s.SessionID))
			s.Close(true)
			return
		}
		if !f.Encrypted {
			s.Log(fmt.Sprintf("session %d: unencrypted frame rejected", s.SessionID))
			s.Close(true)
			return
		}
		plain, ok := CMessDecrypt(s.ClientKey[:], f.Payload, ModeAuth)
		if !ok || len(plain) < 4 {
			s.Log(fmt.Sprintf("session %d: CMessDecrypt failed", s.SessionID))
			s.Close(true)
			return
		}
		opcode := binary.LittleEndian.Uint16(plain[0:2])
		seed := int(binary.LittleEndian.Uint16(plain[2:4]))
		matchedSeed := -1
		cur := s.nextSeed
		for step := 0; step < 16; step++ {
			if seed == cur {
				matchedSeed = cur
				break
			}
			cur = NextSessionSeed(cur)
		}
		if matchedSeed < 0 {
			s.Log(fmt.Sprintf("session %d: bad seed %d (expected %d)", s.SessionID, seed, s.nextSeed))
			s.Close(true)
			return
		}
		s.nextSeed = NextSessionSeed(matchedSeed)
		if s.FirstPktID == 0 {
			s.FirstPktID = opcode
			if opcode == 0 {
				s.Close(true)
				return
			}
			if s.cfg.FirstPacketIDs != nil {
				allowed := false
				for _, id := range s.cfg.FirstPacketIDs {
					if id == opcode {
						allowed = true
						break
					}
				}
				if !allowed {
					s.Log(fmt.Sprintf("session %d: unexpected first opcode %d", s.SessionID, opcode))
					s.Close(true)
					return
				}
			}
		}
		nowMs := time.Now().UnixMilli()
		s.lastActivity.Store(nowMs)
		if opcode != 2309 && opcode != 2587 {
			s.lastInput.Store(nowMs)
		}
		if s.handler != nil {
			s.handler.OnPacket(s, opcode, NewReader(plain, 4), plain)
		}
	}
}
