package matchudp

import "math"

// ToHalf converts float32 to IEEE-754 binary16 matching SharpDX.Half / matchUdp.ts.
func ToHalf(v float32) uint16 {
	x := math.Float32bits(v)
	sign := uint16((x >> 16) & 0x8000)
	exp := int((x>>23)&0xff) - 127 + 15
	mant := x & 0x7fffff
	if exp <= 0 {
		if exp < -10 {
			return sign
		}
		mant = (mant | 0x800000) >> uint(1-exp)
		return sign | uint16((mant+0x1000)>>13)
	}
	if exp >= 31 {
		return sign | 0x7c00
	}
	mant += 0x1000
	if (mant & 0x800000) != 0 {
		mant = 0
		exp++
		if exp >= 31 {
			return sign | 0x7c00
		}
	}
	return sign | uint16(exp<<10) | uint16(mant>>13)
}

// FromHalf converts IEEE-754 binary16 to float32 matching matchUdp.ts.
func FromHalf(h uint16) float32 {
	s := float64(1)
	if (h & 0x8000) != 0 {
		s = -1
	}
	e := int((h >> 10) & 0x1f)
	m := int(h & 0x3ff)
	if e == 0 {
		return float32(s * float64(m) * math.Exp2(-24))
	}
	if e == 31 {
		if m != 0 {
			return float32(math.NaN())
		}
		return float32(s * math.Inf(1))
	}
	return float32(s * (1.0 + float64(m)/1024.0) * math.Exp2(float64(e-15)))
}
