package game

import (
	"context"
	"encoding/binary"
	"io"
	"net"
	"testing"
	"time"
	"unicode/utf16"

	"pb-go/internal/auth"
	"pb-go/internal/config"
	"pb-go/internal/proto/pb"
	"pb-go/internal/shared"
)

func decodeU16(b []byte) string {
	u := make([]uint16, len(b)/2)
	for i := range u {
		u[i] = binary.LittleEndian.Uint16(b[i*2:])
	}
	for len(u) > 0 && u[len(u)-1] == 0 {
		u = u[:len(u)-1]
	}
	return string(utf16.Decode(u))
}

type captureHandler struct {
	sessCh chan *pb.Session
}

func (h *captureHandler) OnPacket(s *pb.Session, _ uint16, _ *pb.Reader, _ []byte) {
	select {
	case h.sessCh <- s:
	default:
	}
}
func (h *captureHandler) OnText(*pb.Session, []byte) {}
func (h *captureHandler) OnClose(*pb.Session, bool)  {}
func (h *captureHandler) KeepIdle(*pb.Session) bool  { return true }

type capturedSession struct {
	sess *pb.Session
	pkts chan []byte
	done func()
}

func makeCapturedSession(t *testing.T, pid int64) *capturedSession {
	t.Helper()
	srvConn, cliConn := net.Pipe()
	h := &captureHandler{sessCh: make(chan *pb.Session, 1)}
	go pb.ServeTCP(srvConn, pb.SessionConfig{SessionID: uint32(pid)}, h)

	pkts := make(chan []byte, 32)
	readOne := func() ([]byte, error) {
		hdr := make([]byte, 2)
		if _, err := io.ReadFull(cliConn, hdr); err != nil {
			return nil, err
		}
		sz := int(binary.LittleEndian.Uint16(hdr))
		if sz < 2 {
			return nil, io.ErrUnexpectedEOF
		}
		body := make([]byte, (sz-2)+5)
		if _, err := io.ReadFull(cliConn, body); err != nil {
			return nil, err
		}
		return body[:sz-2], nil
	}

	// First packet is 2306 ConnectAck containing ClientKey (bytes 32:48 inside mod) & SessionSeed
	ack, err := readOne()
	if err != nil {
		t.Fatalf("read connect ack: %v", err)
	}
	if len(ack) < 20 || binary.LittleEndian.Uint16(ack[0:2]) != 2306 {
		t.Fatalf("expected 2306 connect ack, got len=%d", len(ack))
	}
	modExpLen := int(binary.LittleEndian.Uint16(ack[16:18]))
	modLen := int(binary.LittleEndian.Uint16(ack[18:20]))
	mod := ack[20 : 20+modLen]
	var clientKey [16]byte
	copy(clientKey[:], mod[16:32])
	tail := ack[18+modExpLen:]
	// Format after modulus+exponent: WriteC(118), WriteH(0), WriteH(sessionSeed), WriteD(...)
	seed := int(binary.LittleEndian.Uint16(tail[3:5]))

	// Send one encrypted keepalive (op 2309) to trigger OnPacket and capture *pb.Session
	plain := pb.NewWriter(8).WriteH(2309).WriteH(uint16(seed)).Bytes()
	enc := pb.CMessEncrypt(clientKey[:], plain, pb.ModeAuth, nil)
	go func() {
		for {
			p, err := readOne()
			if err != nil {
				close(pkts)
				return
			}
			pkts <- p
		}
	}()
	wire := pb.BuildEncryptedFrame(enc)
	if _, err := cliConn.Write(wire); err != nil {
		t.Fatalf("write init pkt: %v", err)
	}
	var sess *pb.Session
	select {
	case sess = <-h.sessCh:
	case <-time.After(2 * time.Second):
		t.Fatal("timed out waiting for captured pb.Session")
	}
	return &capturedSession{
		sess: sess,
		pkts: pkts,
		done: func() { _ = cliConn.Close() },
	}
}

func drainPkts(ch <-chan []byte) [][]byte {
	var out [][]byte
	deadline := time.After(40 * time.Millisecond)
	for {
		select {
		case p, ok := <-ch:
			if !ok {
				return out
			}
			out = append(out, p)
			deadline = time.After(15 * time.Millisecond)
		case <-deadline:
			return out
		}
	}
}

func makeTestClient(t *testing.T, mgr *Manager, pid int64, nick string, rank int, isBot bool) (*GameClient, *capturedSession) {
	t.Helper()
	acc := shared.NewAccount(time.Now().Add(-10 * time.Second))
	acc.PlayerID = pid
	acc.Nickname = nick
	acc.Rank = rank
	acc.IsOnline = true
	acc.IsBotSim = isBot
	acc.Status.ServerID = 1
	acc.Status.ChannelID = 0
	acc.Status.RoomID = 255
	var cs *capturedSession
	var cl *GameClient
	if !isBot {
		cs = makeCapturedSession(t, pid)
		t.Cleanup(cs.done)
		acc.Connection = cs.sess
		cl = &GameClient{Mgr: mgr, Session: cs.sess, Player: acc}
	}
	mgr.mu.Lock()
	mgr.accounts[pid] = acc
	if cl != nil {
		mgr.clients[pid] = cl
	}
	mgr.mu.Unlock()
	return cl, cs
}

func TestFriendInviteAcceptRemoveWireFlow(t *testing.T) {
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()

	mgr := NewManager(ctx, &config.Config{}, nil, nil, nil, nil, nil, nil, nil)
	alice, aliceCap := makeTestClient(t, mgr, 101, "AlicePro", 25, false)
	bob, bobCap := makeTestClient(t, mgr, 102, "BobPro", 18, false)
	_, _ = makeTestClient(t, mgr, 9001, "BotShadow", 30, true)

	// 1. Inviting self returns 1812 with friendErrSelf
	wSelf := pb.NewWriter(70)
	_ = auth.CSWriteU(wSelf, "AlicePro", 66)
	alice.handleFriendInvite(1811, pb.NewReader(wSelf.Bytes()))
	frames := drainPkts(aliceCap.pkts)
	if len(frames) != 1 || binary.LittleEndian.Uint16(frames[0][:2]) != 1812 {
		t.Fatalf("expected 1812 err for self invite, got %d frames", len(frames))
	}
	if code := binary.LittleEndian.Uint32(frames[0][2:6]); code != friendErrSelf {
		t.Fatalf("expected friendErrSelf (0x%x), got 0x%x", friendErrSelf, code)
	}

	// 2. Inviting BotSim or missing nick returns 1812 with friendErrNotFound
	wBot := pb.NewWriter(70)
	_ = auth.CSWriteU(wBot, "BotShadow", 66)
	alice.handleFriendInvite(1811, pb.NewReader(wBot.Bytes()))
	frames = drainPkts(aliceCap.pkts)
	if len(frames) != 1 || binary.LittleEndian.Uint16(frames[0][:2]) != 1812 {
		t.Fatalf("expected 1812 err for bot invite, got %d frames", len(frames))
	}
	if code := binary.LittleEndian.Uint32(frames[0][2:6]); code != friendErrNotFound {
		t.Fatalf("expected friendErrNotFound (0x%x), got 0x%x", friendErrNotFound, code)
	}

	// 3. Alice invites Bob (case-insensitive) -> both receive 1815 INSERT with exact client byte layout
	wBob := pb.NewWriter(70)
	_ = auth.CSWriteU(wBob, "bobpro", 66)
	alice.handleFriendInvite(1811, pb.NewReader(wBob.Bytes()))
	aFrames := drainPkts(aliceCap.pkts)
	bFrames := drainPkts(bobCap.pkts)
	if len(aFrames) != 1 || binary.LittleEndian.Uint16(aFrames[0][:2]) != 1815 {
		t.Fatalf("expected Alice to receive 1815, got %d frames", len(aFrames))
	}
	if len(bFrames) != 1 || binary.LittleEndian.Uint16(bFrames[0][:2]) != 1815 {
		t.Fatalf("expected Bob to receive 1815, got %d frames", len(bFrames))
	}
	af := aFrames[0]
	if af[2] != 1 || af[3] != 0 {
		t.Fatalf("expected cs=1 idx=0, got cs=%d idx=%d", af[2], af[3])
	}
	nlen := int(af[4])
	if nlen != len("BobPro")+1 {
		t.Fatalf("expected nlen=%d, got %d", len("BobPro")+1, nlen)
	}
	off := 5
	gotNick := decodeU16(af[off : off+nlen*2])
	off += nlen * 2
	gotPid := int64(binary.LittleEndian.Uint64(af[off : off+8]))
	off += 8
	gotStatus := binary.LittleEndian.Uint32(af[off : off+4])
	off += 4
	off += 4 // flag
	gotRank := int(af[off])
	off += 1
	off += 6 // tail
	if gotNick != "BobPro" || gotPid != 102 || gotRank != 18 || (gotStatus>>28) != friendStateSent || off != len(af) {
		t.Fatalf("unexpected 1815 wire decode: nick=%q pid=%d rank=%d status=0x%x off=%d len=%d", gotNick, gotPid, gotRank, gotStatus, off, len(af))
	}

	// 4. Duplicate invite returns 1812 with friendErrAlready
	alice.Player.Touch("friendInvite", mgr.Cfg.Now().Add(-2*time.Second))
	wDup := pb.NewWriter(70)
	_ = auth.CSWriteU(wDup, "BobPro", 66)
	alice.handleFriendInvite(1811, pb.NewReader(wDup.Bytes()))
	frames = drainPkts(aliceCap.pkts)
	if len(frames) != 1 || binary.LittleEndian.Uint16(frames[0][:2]) != 1812 || binary.LittleEndian.Uint32(frames[0][2:6]) != friendErrAlready {
		t.Fatalf("expected friendErrAlready on duplicate invite, got %d frames", len(frames))
	}

	// 5. Bob accepts Alice (1816 idx=0) -> Bob gets 1815 Accept(cs=2, 24 zero tail) + Update(cs=4), Alice gets 1815 Update(cs=4)
	bob.handleFriendAccept(pb.NewReader([]byte{0}))
	bFrames = drainPkts(bobCap.pkts)
	aFrames = drainPkts(aliceCap.pkts)
	if len(bFrames) != 2 || bFrames[0][2] != 2 || len(bFrames[0]) != 4+24 || bFrames[1][2] != 4 {
		t.Fatalf("unexpected Bob accept frames: count=%d", len(bFrames))
	}
	if len(aFrames) != 1 || aFrames[0][2] != 4 {
		t.Fatalf("unexpected Alice update frames after accept: %d", len(aFrames))
	}
	if alice.Player.Friends[0].State != 0 || bob.Player.Friends[0].State != 0 {
		t.Fatalf("expected both states == 0 after accept")
	}

	// 6. Alice removes Bob (1820 idx=0) -> Alice gets 1815 Delete(cs=3) + 1821(0) + 1810(0); Bob gets 1815 Update(cs=4, offline)
	alice.Player.Touch("friendDelete", mgr.Cfg.Now().Add(-2*time.Second))
	alice.handleFriendRemove(pb.NewReader([]byte{0}))
	aFrames = drainPkts(aliceCap.pkts)
	bFrames = drainPkts(bobCap.pkts)
	if len(aFrames) != 3 || binary.LittleEndian.Uint16(aFrames[0][:2]) != 1815 || aFrames[0][2] != 3 ||
		binary.LittleEndian.Uint16(aFrames[1][:2]) != 1821 || binary.LittleEndian.Uint32(aFrames[1][2:6]) != 0 ||
		binary.LittleEndian.Uint16(aFrames[2][:2]) != 1810 || aFrames[2][2] != 0 {
		t.Fatalf("unexpected Alice remove frames: count=%d", len(aFrames))
	}
	if len(bFrames) != 1 || binary.LittleEndian.Uint16(bFrames[0][:2]) != 1815 || !bob.Player.Friends[0].Removed {
		t.Fatalf("expected Bob to receive 1815 removed update")
	}
}
