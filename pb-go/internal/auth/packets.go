package auth

import (
	"fmt"
	"net"
	"strconv"
	"strings"

	"pb-go/internal/proto/pb"
)

const (
	ErrSuccess               uint32 = 0x00000000
	ErrFail                  uint32 = 0x80000000
	ErrLoginAlreadyLogin     uint32 = 0x80000101
	ErrLoginTimeout2         uint32 = 0x80000106
	ErrLoginBlockAccount     uint32 = 0x80000107
	ErrLoginIDPassIncorrect  uint32 = 0x80000117
	ErrLoginBlockIP          uint32 = 0x80000121
	ErrDisconnectInvalidAuth uint32 = 0x80000100
)

var SChannelType = map[string]int{
	"all": 0, "training": 1, "novice": 2, "public": 3, "expert": 4,
	"clan": 5, "combination": 6, "championship": 7, "nation": 8,
}

var ChannelType = map[string]int{
	"blocked": -1, "unk": 0, "public": 1, "training": 2, "novice": 3,
	"clan": 4, "special": 5, "expert": 6, "championship": 7,
	"unk_14": 14, "ch_pw": 111, "ch_ip": 120,
}

func ParseEnum(table map[string]int, value string) (int, error) {
	k := strings.ToLower(strings.TrimSpace(value))
	if v, ok := table[k]; ok {
		return v, nil
	}
	if n, err := strconv.Atoi(strings.TrimSpace(value)); err == nil {
		return n, nil
	}
	return 0, fmt.Errorf("enum value not found: %s", value)
}

func ValidateKey(playerID int64, sessionID uint32, hwSpec0 uint32) uint32 {
	a := hwSpec0 % 999
	p := playerID % 999
	if p < 0 {
		p += 999
	}
	s := sessionID % 999
	v, _ := strconv.ParseUint(fmt.Sprintf("%03d%03d%03d", a, p, s), 10, 32)
	return uint32(v)
}

func csWriteS(w *pb.Writer, text string, count int) {
	b := []byte(text)
	w.WriteB(b)
	if count > len(b) {
		w.Zeros(count - len(b))
	}
}

func LoginAck(errCode, verificationKey, features uint32, playerID int64, username string, hasAccount bool) []byte {
	w := pb.NewWriter(128).
		WriteH(1283).WriteH(0).WriteD(verificationKey).
		WriteB([]byte{0x01, 0x03, 0x00}).Zeros(9).
		WriteD(features).WriteH(1531).Zeros(16)
	if errCode == ErrSuccess && hasAccount {
		pid := strconv.FormatInt(playerID, 10)
		w.WriteC(uint8(len(pid)))
		csWriteS(w, pid, len(pid))
		w.WriteC(0).WriteC(uint8(len(username)))
		csWriteS(w, username, len(username))
		w.WriteI64(playerID)
	} else {
		w.Zeros(11)
	}
	return w.WriteD(errCode).Bytes()
}

func PointCashAck(errCode uint32, cash, gold, tags int) []byte {
	return pb.NewWriter(20).WriteH(1061).WriteD(errCode).WriteI32(int32(cash)).WriteI32(int32(gold)).WriteI32(int32(tags)).Bytes()
}

type ServerEntry struct {
	ID             int
	State          bool
	Host           string
	Port           int
	Type           int
	MaxPlayers     int
	LastPlayers    int
	ChannelPlayers int
	Gateway        string
}

type ChannelEntry struct {
	ServerID     int
	ID           int
	Type         int
	TotalPlayers int
}

func ipBytes(host string) ([4]byte, error) {
	var out [4]byte
	ip := net.ParseIP(host).To4()
	if ip == nil {
		return out, fmt.Errorf("invalid IPv4 host: %s", host)
	}
	copy(out[:], ip)
	return out, nil
}

func GameServerStateAck(servers []ServerEntry, channels []ChannelEntry) ([]byte, error) {
	w := pb.NewWriter(256).WriteH(2400).WriteH(0).WriteC(uint8(len(servers)))
	for _, s := range servers {
		ip, err := ipBytes(s.Host)
		if err != nil {
			return nil, err
		}
		st := uint32(0)
		if s.State {
			st = 1
		}
		w.WriteD(st).WriteB(ip[:]).WriteB(ip[:]).WriteH(uint16(s.Port)).WriteC(uint8(s.Type)).
			WriteH(uint16(s.MaxPlayers)).WriteI32(int32(s.LastPlayers))
		if s.ID != 0 {
			for _, c := range channels {
				if c.ServerID == s.ID {
					w.WriteC(uint8(c.Type))
				}
			}
			w.WriteC(uint8(s.Type)).WriteC(0).WriteH(0)
		} else {
			w.WriteB([]byte{0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x0e, 0x00, 0x00, 0x00, 0x00})
		}
	}
	return w.WriteC(0).Bytes(), nil
}

func ChannelListAck(server ServerEntry, channels []ChannelEntry) []byte {
	w := pb.NewWriter(64).WriteH(2333).WriteD(0).WriteD(1).WriteD(0).WriteH(0).WriteC(0).WriteC(uint8(len(channels)))
	for _, c := range channels {
		w.WriteH(uint16(c.TotalPlayers))
	}
	return w.WriteH(310).WriteH(uint16(server.ChannelPlayers)).WriteC(uint8(len(channels))).WriteC(0).Bytes()
}

func UserLeaveAck(errCode uint32) []byte {
	return pb.NewWriter(10).WriteH(2329).WriteD(errCode).WriteH(0).Bytes()
}

func DisconnectionSuccessAck(errCode uint32) []byte {
	return pb.NewWriter(8).WriteH(3074).WriteD(errCode).Bytes()
}

func AccountKickAck() []byte {
	return pb.NewWriter(24).WriteH(2009).Zeros(19).WriteC(0).Bytes()
}

func ServerMessageErrorAck(errCode uint32) []byte {
	return pb.NewWriter(8).WriteH(3078).WriteD(errCode).Bytes()
}
