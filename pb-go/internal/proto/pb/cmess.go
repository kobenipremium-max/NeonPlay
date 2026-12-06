package pb

import (
	"crypto/rand"
	"encoding/binary"
)

const (
	ModeAuth      = 1
	ModeGame      = 2
	EncryptedFlag = 0x8000
)

type CMessRandom struct {
	R0, R1, R2 byte
}

func bitsAt(reg *[8]byte, bitPos int) byte {
	byteIdx := (bitPos >> 3) & 7
	bitOff := uint(bitPos & 7)
	if bitOff != 0 {
		lo := (reg[byteIdx] & (0xff >> bitOff)) << bitOff
		hi := reg[(byteIdx+1)&7] >> (8 - bitOff)
		return lo + hi
	}
	return reg[byteIdx]
}

func updateState(k0, k1 *[8]byte, c byte) {
	k0[0] ^= c
	k0[2] ^= c
	k0[4] ^= c
	k0[6] ^= c
	k1[1] ^= c
	k1[3] ^= c
	k1[5] ^= c
	k1[7] ^= c
}

type keystream struct {
	k0, k1 [8]byte
	v18    int
	runXor byte
	p0, p1 int
	step   int
}

func newKeystream(key []byte, r0, r1, r2 byte, mode int) keystream {
	var ks keystream
	copy(ks.k0[:], key[:8])
	copy(ks.k1[:], key[8:16])
	var initPos0, r2adj int
	switch mode {
	case ModeAuth:
		initPos0 = int(r2>>4) + int(r0)
		r2adj = int(r2 & 0x0f)
		ks.step = 8
	case ModeGame:
		initPos0 = int(r2&0x0f) + int(r0)
		r2adj = int(r2 >> 4)
		ks.step = 14
	default:
		initPos0 = int(r2) + int(r0)
		r2adj = int(r2)
		ks.step = 12
	}
	ks.p0 = initPos0
	ks.p1 = r2adj + int(r1)
	return ks
}

func (ks *keystream) next() byte {
	s0 := bitsAt(&ks.k0, ks.v18+ks.p0)
	s1 := bitsAt(&ks.k1, ks.v18+ks.p1)
	ks.runXor ^= s0 ^ s1
	ks.v18 += int(ks.runXor) + ks.step
	return ks.runXor
}

func (ks *keystream) feed(c byte) {
	updateState(&ks.k0, &ks.k1, c)
}

func randomCMessHeader() CMessRandom {
	var b [3]byte
	_, _ = rand.Read(b[:])
	return CMessRandom{R0: b[0] % 64, R1: b[1] % 64, R2: b[2]}
}

func CMessEncrypt(key, src []byte, mode int, rnd *CMessRandom) []byte {
	r := randomCMessHeader()
	if rnd != nil {
		r = *rnd
	}
	padLen := ((2 - len(src)) & 7) + 2
	ks := newKeystream(key, r.R0, r.R1, r.R2, mode)
	dst := make([]byte, 4+len(src)+padLen)
	dst[0] = r.R0
	dst[1] = r.R1
	dst[2] = r.R2
	dst[3] = byte(padLen)
	o := 4
	for _, b := range src {
		c := ks.next() ^ b
		dst[o] = c
		o++
		ks.feed(c)
	}
	for i := 0; i < padLen; i++ {
		c := byte(padLen) ^ ks.next()
		dst[o] = c
		o++
		ks.feed(c)
	}
	return dst
}

func CMessDecrypt(key, ct []byte, mode int) ([]byte, bool) {
	if len(key) < 16 || len(ct) < 4 {
		return nil, false
	}
	padLen := int(ct[3])
	if padLen < 2 || padLen > 9 {
		return nil, false
	}
	dataLen := len(ct) - 4 - padLen
	if dataLen < 0 {
		return nil, false
	}
	ks := newKeystream(key, ct[0], ct[1], ct[2], mode)
	plain := make([]byte, dataLen)
	i := 4
	for j := 0; j < dataLen; j++ {
		plain[j] = ks.next() ^ ct[i]
		ks.feed(ct[i])
		i++
	}
	var pad0, pad1 byte
	for j := 0; j < padLen; j++ {
		p := ks.next() ^ ct[i]
		ks.feed(ct[i])
		if j == 0 {
			pad0 = p
		} else if j == 1 {
			pad1 = p
		}
		i++
	}
	if int(pad0) != padLen || int(pad1) != padLen {
		return nil, false
	}
	return plain, true
}

func BuildEncryptedFrame(cmess []byte) []byte {
	hw := uint16(len(cmess)) | EncryptedFlag
	frame := make([]byte, 3+len(cmess))
	binary.LittleEndian.PutUint16(frame[0:2], hw)
	copy(frame[2:], cmess)
	return frame
}

func NextSessionSeed(seed int) int {
	return int((int32(seed)*214013 + 2531011) >> 16) & 0x7fff
}

type Frame struct {
	Payload   []byte
	Encrypted bool
}

type FrameDecoder struct {
	pending []byte
}

func (d *FrameDecoder) Push(chunk []byte) []Frame {
	var buf []byte
	if len(d.pending) == 0 {
		buf = chunk
	} else {
		buf = make([]byte, len(d.pending)+len(chunk))
		copy(buf, d.pending)
		copy(buf[len(d.pending):], chunk)
	}
	var out []Frame
	off := 0
	for off+2 <= len(buf) {
		hw := binary.LittleEndian.Uint16(buf[off : off+2])
		encrypted := (hw & EncryptedFlag) != 0
		pl := int(hw & 0x7fff)
		wire := 5 + pl
		if encrypted {
			wire = 3 + pl
		}
		if off+wire > len(buf) {
			break
		}
		if pl >= 2 {
			p := make([]byte, pl)
			copy(p, buf[off+2:off+2+pl])
			out = append(out, Frame{Payload: p, Encrypted: encrypted})
		}
		off += wire
	}
	rem := len(buf) - off
	if rem == 0 {
		d.pending = d.pending[:0]
	} else {
		next := make([]byte, rem)
		copy(next, buf[off:])
		d.pending = next
	}
	return out
}
