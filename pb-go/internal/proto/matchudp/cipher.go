package matchudp

import (
	"crypto/rand"
	"encoding/binary"
	"math"
)

func tap4(buf *[4]byte, bit uint32) byte {
	i := (bit >> 3) & 3
	sh := bit & 7
	if sh == 0 {
		return buf[i]
	}
	next := buf[(i+1)&3]
	return byte(((next >> (8 - sh)) + ((buf[i] & (0xff >> sh)) << sh)) & 0xff)
}

func Udp121PadLen(plainLen int) int {
	return ((2 - plainLen) & 7) + 2
}

// Udp121EncryptC2S encrypts client->server game payload (inverse of Udp121Cipher.Decrypt).
func Udp121EncryptC2S(plain, key1, key2 []byte, rnd func() float64) []byte {
	var k1, k2 [4]byte
	copy(k1[:], key1)
	copy(k2[:], key2)
	if rnd == nil {
		var b [12]byte
		_, _ = rand.Read(b[:])
		idx := 0
		rnd = func() float64 {
			v := binary.LittleEndian.Uint32(b[idx : idx+4])
			idx = (idx + 4) % 12
			return float64(v) / 4294967296.0
		}
	}
	iv1 := byte(math.Floor(rnd() * 32))
	iv2 := byte(math.Floor(rnd() * 32))
	mix := byte(math.Floor(rnd() * 256))
	padLen := Udp121PadLen(len(plain))
	out := make([]byte, 4+len(plain)+padLen)
	out[0] = iv1
	out[1] = iv2
	out[2] = mix
	out[3] = byte(padLen)
	idx1 := uint32(((mix & 0xf) + iv1) & 0xff)
	idx2 := uint32(((mix >> 4) + iv2) & 0xff)
	var fb byte
	var jit uint32
	for i := 0; i < len(plain)+padLen; i++ {
		fb = fb ^ tap4(&k1, idx1+jit) ^ tap4(&k2, idx2+jit)
		p := byte(padLen)
		if i < len(plain) {
			p = plain[i]
		}
		c := fb ^ p
		out[4+i] = c
		jit += uint32(fb) + 8
		k1[0] ^= c
		k1[2] ^= c
		k2[1] ^= c
		k2[3] ^= c
	}
	return out
}

// Udp121DecryptC2S decrypts a client->server blob (Server.Match Udp121Cipher.Decrypt).
func Udp121DecryptC2S(blob []byte, length int, key1, key2 []byte) ([]byte, bool) {
	return Udp121DecryptC2STo(nil, blob, length, key1, key2)
}

// Udp121DecryptC2STo decrypts a client->server blob into dst if capacity allows (reusing dst to avoid heap allocation).
func Udp121DecryptC2STo(dst, blob []byte, length int, key1, key2 []byte) ([]byte, bool) {
	if length < 4 || length > len(blob) {
		return nil, false
	}
	iv1, iv2, mix, padLen := blob[0], blob[1], blob[2], int(blob[3])
	ctLen := length - 4 - padLen
	if ctLen < 0 {
		return nil, false
	}
	var k1, k2 [4]byte
	copy(k1[:], key1)
	copy(k2[:], key2)
	idx1 := uint32(((mix & 0xf) + iv1) & 0xff)
	idx2 := uint32(((mix >> 4) + iv2) & 0xff)
	var fb byte
	var jit uint32
	var plain []byte
	if cap(dst) >= ctLen {
		plain = dst[:ctLen]
	} else {
		plain = make([]byte, ctLen)
	}
	for i := 0; i < ctLen; i++ {
		fb = fb ^ tap4(&k1, idx1+jit) ^ tap4(&k2, idx2+jit)
		c := blob[4+i]
		plain[i] = fb ^ c
		jit += uint32(fb) + 8
		k1[0] ^= c
		k1[2] ^= c
		k2[1] ^= c
		k2[3] ^= c
	}
	return plain, true
}

// Udp121EncryptS2CTo writes the encrypted server->client blob directly into dst (must have length >= 4+len(plain)+Udp121PadLen(len(plain))).
func Udp121EncryptS2CTo(dst, plain []byte, key1 [4]byte, rand7 [7]byte) uint32 {
	key2 := binary.LittleEndian.Uint32(rand7[0:4])
	k1 := key1
	var k2 [4]byte
	copy(k2[:], rand7[0:4])
	iv1 := rand7[4] & 31
	iv2 := rand7[5] & 31
	mix := rand7[6]
	padLen := Udp121PadLen(len(plain))
	dst[0] = iv1
	dst[1] = iv2
	dst[2] = mix
	dst[3] = byte(padLen)
	idx1 := uint32((iv1 + (mix >> 4)) & 0xff)
	idx2 := uint32((iv2 + (mix & 15)) & 0xff)
	var fb byte
	var jit uint32
	total := len(plain) + padLen
	for i := 0; i < total; i++ {
		fb = fb ^ tap4(&k1, idx1+jit) ^ tap4(&k2, idx2+jit)
		p := byte(padLen)
		if i < len(plain) {
			p = plain[i]
		}
		c := fb ^ p
		dst[4+i] = c
		jit += uint32(fb) + 14
		k1[0] ^= c
		k1[2] ^= c
		k2[1] ^= c
		k2[3] ^= c
	}
	return key2
}

// Udp121EncryptS2C encrypts server->client game payload (Udp121Cipher.EncryptServerToClient).
func Udp121EncryptS2C(plain, key1, rand7 []byte) (blob []byte, key2 uint32) {
	var r7 [7]byte
	if len(rand7) < 7 {
		_, _ = rand.Read(r7[:])
	} else {
		copy(r7[:], rand7[:7])
	}
	var k1 [4]byte
	copy(k1[:], key1)
	padLen := Udp121PadLen(len(plain))
	blob = make([]byte, 4+len(plain)+padLen)
	key2 = Udp121EncryptS2CTo(blob, plain, k1, r7)
	return blob, key2
}

// Udp121DecryptS2C decrypts server->client blob.
func Udp121DecryptS2C(blob, key1, key2 []byte) ([]byte, bool) {
	if len(blob) < 4 {
		return nil, false
	}
	iv1, iv2, mix, padLen := blob[0], blob[1], blob[2], int(blob[3])
	ctLen := len(blob) - 4 - padLen
	if ctLen < 0 {
		return nil, false
	}
	var k1, k2 [4]byte
	copy(k1[:], key1)
	copy(k2[:], key2)
	idx1 := uint32((iv1 + (mix >> 4)) & 0xff)
	idx2 := uint32((iv2 + (mix & 15)) & 0xff)
	var fb byte
	var jit uint32
	out := make([]byte, ctLen)
	for i := 0; i < ctLen; i++ {
		fb = fb ^ tap4(&k1, idx1+jit) ^ tap4(&k2, idx2+jit)
		c := blob[4+i]
		out[i] = fb ^ c
		jit += uint32(fb) + 14
		k1[0] ^= c
		k1[2] ^= c
		k2[1] ^= c
		k2[3] ^= c
	}
	return out, true
}
