package server

import (
	"encoding/json"
	"fmt"
	"net"
	"strconv"
	"strings"
	"time"

	"github.com/pion/ice/v4"
	"github.com/pion/webrtc/v4"

	"pb-go/internal/proto/matchudp"
)

type rtcEngine struct {
	udpConn net.PacketConn
	udpMux  ice.UDPMux
	api     *webrtc.API
}

func newRTCEngine(udpAddr, publicIP string) (*rtcEngine, error) {
	addr := strings.TrimSpace(udpAddr)
	if addr == "" || strings.EqualFold(addr, "off") || strings.EqualFold(addr, "none") {
		return nil, nil
	}
	uaddr, err := net.ResolveUDPAddr("udp4", addr)
	if err != nil {
		return nil, fmt.Errorf("resolve udp %s: %w", addr, err)
	}
	conn, err := net.ListenUDP("udp4", uaddr)
	if err != nil {
		return nil, fmt.Errorf("listen udp %s: %w", addr, err)
	}
	// Best-effort larger kernel socket buffers for bursty FPS traffic.
	_ = conn.SetReadBuffer(4 * 1024 * 1024)
	_ = conn.SetWriteBuffer(4 * 1024 * 1024)

	udpMux := webrtc.NewICEUDPMux(nil, conn)
	se := webrtc.SettingEngine{}
	se.SetICEUDPMux(udpMux)
	se.SetNetworkTypes([]webrtc.NetworkType{webrtc.NetworkTypeUDP4})
	if uaddr.IP != nil && uaddr.IP.IsLoopback() {
		se.SetIncludeLoopbackCandidate(true)
	}
	if pub := strings.TrimSpace(publicIP); pub != "" {
		se.SetNAT1To1IPs([]string{pub}, webrtc.ICECandidateTypeHost)
	}
	se.SetICETimeouts(6*time.Second, 15*time.Second, 2*time.Second)

	api := webrtc.NewAPI(webrtc.WithSettingEngine(se))
	return &rtcEngine{
		udpConn: conn,
		udpMux:  udpMux,
		api:     api,
	}, nil
}

func (e *rtcEngine) LocalAddr() net.Addr {
	if e == nil || e.udpConn == nil {
		return nil
	}
	return e.udpConn.LocalAddr()
}

func (e *rtcEngine) Close() error {
	if e == nil {
		return nil
	}
	var err error
	if e.udpMux != nil {
		err = e.udpMux.Close()
	}
	if e.udpConn != nil {
		if cerr := e.udpConn.Close(); cerr != nil && err == nil {
			err = cerr
		}
	}
	return err
}

func boolPtr(v bool) *bool    { return &v }
func u16Ptr(v uint16) *uint16 { return &v }

func (p *peerConn) handleRTCOffer(offerSDP string) {
	if p.srv.rtc == nil || p.closed.Load() || offerSDP == "" {
		return
	}
	pc, err := p.srv.rtc.api.NewPeerConnection(webrtc.Configuration{})
	if err != nil {
		p.srv.logLine(fmt.Sprintf("[match-rtc] %s new PeerConnection error: %v", p.id, err))
		return
	}

	dcRel, err := pc.CreateDataChannel("rel", &webrtc.DataChannelInit{
		Negotiated: boolPtr(true),
		ID:         u16Ptr(0),
		Ordered:    boolPtr(true),
	})
	if err != nil {
		_ = pc.Close()
		return
	}
	dcUnrel, err := pc.CreateDataChannel("unrel", &webrtc.DataChannelInit{
		Negotiated:     boolPtr(true),
		ID:             u16Ptr(1),
		Ordered:        boolPtr(false),
		MaxRetransmits: u16Ptr(0),
	})
	if err != nil {
		_ = pc.Close()
		return
	}

	p.rtcMu.Lock()
	oldPC := p.pc
	p.pc = pc
	p.dcRelPtr.Store(dcRel)
	p.dcUnrelPtr.Store(dcUnrel)
	p.dcOpenMask.Store(0)
	p.rtcActive.Store(false)
	pending := p.pendingICE
	p.pendingICE = nil
	p.rtcMu.Unlock()

	if oldPC != nil {
		_ = oldPC.Close()
	}

	isCurrentPC := func() bool {
		p.rtcMu.Lock()
		cur := p.pc == pc
		p.rtcMu.Unlock()
		return cur
	}

	markBit := func(bit uint32, up bool) {
		if !isCurrentPC() {
			return
		}
		for {
			cur := p.dcOpenMask.Load()
			var next uint32
			if up {
				next = cur | bit
			} else {
				next = cur &^ bit
			}
			if p.dcOpenMask.CompareAndSwap(cur, next) {
				p.rtcActive.Store(next == 3 && !p.closed.Load())
				return
			}
		}
	}

	wireDC := func(dc *webrtc.DataChannel, bit uint32) {
		dc.OnOpen(func() {
			markBit(bit, true)
		})
		dc.OnClose(func() {
			markBit(bit, false)
		})
		dc.OnMessage(func(msg webrtc.DataChannelMessage) {
			if p.closed.Load() {
				return
			}
			if msg.IsString {
				var tm struct {
					T  string  `json:"t"`
					T0 float64 `json:"t0"`
				}
				if json.Unmarshal(msg.Data, &tm) == nil && tm.T == "ping" {
					pong := make([]byte, 0, 48)
					pong = append(pong, `{"t":"pong","t0":`...)
					pong = strconv.AppendFloat(pong, tm.T0, 'f', -1, 64)
					pong = append(pong, '}')
					if u := p.dcUnrelPtr.Load(); u != nil && (p.dcOpenMask.Load()&2) != 0 {
						_ = u.SendText(string(pong))
					} else {
						_ = dc.SendText(string(pong))
					}
				}
				return
			}
			if len(msg.Data) < 22 {
				return
			}
			h, ok := matchudp.ReadHeader(msg.Data)
			if !ok || int(h.Slot) != p.slot {
				return
			}
			p.srv.receiveDatagram(p, msg.Data)
		})
	}

	wireDC(dcRel, 1)
	wireDC(dcUnrel, 2)

	pc.OnConnectionStateChange(func(st webrtc.PeerConnectionState) {
		if !isCurrentPC() {
			return
		}
		if st == webrtc.PeerConnectionStateFailed || st == webrtc.PeerConnectionStateDisconnected || st == webrtc.PeerConnectionStateClosed {
			p.rtcActive.Store(false)
		}
	})

	if err := pc.SetRemoteDescription(webrtc.SessionDescription{
		Type: webrtc.SDPTypeOffer,
		SDP:  offerSDP,
	}); err != nil {
		p.srv.logLine(fmt.Sprintf("[match-rtc] %s SetRemoteDescription error: %v", p.id, err))
		_ = pc.Close()
		return
	}

	for _, cand := range pending {
		_ = pc.AddICECandidate(cand)
	}

	answer, err := pc.CreateAnswer(nil)
	if err != nil {
		p.srv.logLine(fmt.Sprintf("[match-rtc] %s CreateAnswer error: %v", p.id, err))
		_ = pc.Close()
		return
	}

	gatherDone := webrtc.GatheringCompletePromise(pc)
	if err := pc.SetLocalDescription(answer); err != nil {
		p.srv.logLine(fmt.Sprintf("[match-rtc] %s SetLocalDescription error: %v", p.id, err))
		_ = pc.Close()
		return
	}

	select {
	case <-gatherDone:
	case <-time.After(2 * time.Second):
	case <-p.done:
		_ = pc.Close()
		return
	}

	ld := pc.LocalDescription()
	if ld == nil || p.closed.Load() {
		return
	}
	respBytes, _ := json.Marshal(map[string]any{
		"t":   "rtc_answer",
		"sdp": ld.SDP,
	})
	p.enqueueControl(respBytes)
}

func (p *peerConn) handleRTCIce(raw json.RawMessage) {
	if p.srv.rtc == nil || p.closed.Load() || len(raw) == 0 {
		return
	}
	var cand webrtc.ICECandidateInit
	if err := json.Unmarshal(raw, &cand); err != nil || cand.Candidate == "" {
		return
	}
	p.rtcMu.Lock()
	pc := p.pc
	hasRemote := pc != nil && pc.RemoteDescription() != nil
	if !hasRemote {
		if len(p.pendingICE) < 32 {
			p.pendingICE = append(p.pendingICE, cand)
		}
		p.rtcMu.Unlock()
		return
	}
	p.rtcMu.Unlock()
	_ = pc.AddICECandidate(cand)
}

func (p *peerConn) closeRTC() {
	p.rtcActive.Store(false)
	p.dcOpenMask.Store(0)
	p.dcRelPtr.Store(nil)
	p.dcUnrelPtr.Store(nil)
	p.rtcMu.Lock()
	pc := p.pc
	p.pc = nil
	p.pendingICE = nil
	p.rtcMu.Unlock()
	if pc != nil {
		_ = pc.Close()
	}
}

func (p *peerConn) sendRTC(data []byte, reliable bool) bool {
	if !p.rtcActive.Load() {
		return false
	}
	if reliable {
		dc := p.dcRelPtr.Load()
		if dc == nil {
			p.rtcActive.Store(false)
			return false
		}
		if err := dc.Send(data); err != nil {
			p.rtcActive.Store(false)
			return false
		}
		return true
	}
	dc := p.dcUnrelPtr.Load()
	if dc == nil {
		p.rtcActive.Store(false)
		return false
	}
	// Backpressure: drop stale movement/state frame if SCTP queue exceeds 16 KB.
	if dc.BufferedAmount() > 16384 {
		return true
	}
	if err := dc.Send(data); err != nil {
		p.rtcActive.Store(false)
		return false
	}
	return true
}
