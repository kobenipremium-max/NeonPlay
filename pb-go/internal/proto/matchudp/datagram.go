package matchudp

import (
	"encoding/binary"
	"math"
)

const (
	OpPVP        uint8 = 3
	OpPVE        uint8 = 4
	OpRegister   uint8 = 65
	OpConnect    uint8 = 66
	OpUnregister uint8 = 67
	OpPing       uint8 = 97
)

type MatchHeader struct {
	Opcode      uint8
	Slot        uint8
	Time        float32
	Round       uint8
	Length      uint16
	Respawn     uint8
	RoundNumber uint8
	AccountID   uint8
	Unk1        uint8
	Unk2        uint32
}

type RoomKey struct {
	UniqueRoomID uint32
	RoomSeed     uint32
}

func WriteHeader(w *Writer, h MatchHeader, length uint16) {
	w.WriteC(h.Opcode).WriteC(h.Slot).WriteT(h.Time).WriteC(h.Round).WriteH(length).
		WriteC(h.Respawn).WriteC(h.RoundNumber).WriteC(h.AccountID).WriteC(h.Unk1).WriteD(h.Unk2)
}

func ReadHeader(data []byte) (MatchHeader, bool) {
	if len(data) < 17 {
		return MatchHeader{}, false
	}
	return MatchHeader{
		Opcode:      data[0],
		Slot:        data[1],
		Time:        math.Float32frombits(binary.LittleEndian.Uint32(data[2:6])),
		Round:       data[6],
		Length:      binary.LittleEndian.Uint16(data[7:9]),
		Respawn:     data[9],
		RoundNumber: data[10],
		AccountID:   data[11],
		Unk1:        data[12],
		Unk2:        binary.LittleEndian.Uint32(data[13:17]),
	}, true
}

func BuildHandshake(opcode uint8, slot, accountID uint8, key RoomKey, dedicationSlot ...uint8) []byte {
	ded := uint8(255)
	if len(dedicationSlot) > 0 {
		ded = dedicationSlot[0]
	}
	w := NewWriter(38)
	WriteHeader(w, MatchHeader{Opcode: opcode, Slot: slot, AccountID: accountID}, 38)
	w.WriteD(0x34282e8c).WriteD(0x2b3c3014).WriteD(0x000705e4)
	w.WriteD(key.UniqueRoomID).WriteD(key.RoomSeed).WriteC(ded)
	return w.Bytes()
}

func BuildGameData(h MatchHeader, actions []byte, key RoomKey, rnd func() float64) []byte {
	var unk2 uint32
	if rnd != nil {
		unk2 = uint32(math.Floor(rnd() * 4294967296.0))
	} else {
		// Fallback to Udp121EncryptC2S random via header time bytes + random unk2
		var b [4]byte
		blobTmp := Udp121EncryptC2S(nil, b[:], b[:], nil)
		unk2 = binary.LittleEndian.Uint32(blobTmp[:4])
	}
	var timeBytes [4]byte
	var unk2Bytes [4]byte
	binary.LittleEndian.PutUint32(timeBytes[:], math.Float32bits(h.Time))
	binary.LittleEndian.PutUint32(unk2Bytes[:], unk2)
	blob := Udp121EncryptC2S(actions, timeBytes[:], unk2Bytes[:], rnd)
	tw := NewWriter(9)
	tw.WriteD(key.UniqueRoomID).WriteC(255).WriteD(key.RoomSeed)
	trailer := tw.Bytes()
	region := make([]byte, len(blob)+9)
	copy(region, blob)
	copy(region[len(blob):], trailer)
	length := uint16(25 + len(region))
	w := NewWriter(int(length))
	h.Opcode = OpPVP
	h.Unk2 = unk2
	WriteHeader(w, h, length)
	w.WriteD(0).WriteD(0)
	w.WriteB(BitwiseEncrypt(region, (int(length)%6)+1))
	return w.Bytes()
}

func BuildPing(slot, accountID uint8, key RoomKey, t float32) []byte {
	tw := NewWriter(9)
	tw.WriteD(key.UniqueRoomID).WriteC(255).WriteD(key.RoomSeed)
	trailer := tw.Bytes()
	length := uint16(17 + len(trailer))
	w := NewWriter(int(length))
	WriteHeader(w, MatchHeader{Opcode: OpPing, Slot: slot, Time: t, AccountID: accountID}, length)
	w.WriteB(BitwiseEncrypt(trailer, (int(length)%6)+1))
	return w.Bytes()
}

func DecodeServerGameData(data []byte) (MatchHeader, []byte, bool) {
	if len(data) < 25 {
		return MatchHeader{}, nil, false
	}
	h, ok := ReadHeader(data)
	if !ok || int(h.Length) > len(data) || int(h.Length) < 25 {
		return MatchHeader{}, nil, false
	}
	region := BitwiseDecrypt(data[25:int(h.Length)], (int(h.Length)%6)+1)
	actions, ok := Udp121DecryptS2C(region, data[2:6], data[13:17])
	if !ok {
		return MatchHeader{}, nil, false
	}
	return h, actions, true
}
