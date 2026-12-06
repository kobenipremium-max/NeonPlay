package shared

import "math"

const (
	NoFakeRank   = 255
	fallbackRank = 50
)

func IsValidRank(r int) bool {
	return (r >= 0 && r <= 56) || (r >= 58 && r <= 60) || (r >= 97 && r <= 99) || (r >= 101 && r <= 112)
}

func IsStaffRank(r int) bool {
	return r == 98 || r == 99
}

func SanitizeRank(r int) int {
	if IsValidRank(r) {
		return r
	}
	return fallbackRank
}

func ResolveRank(real, fake int) int {
	if fake != NoFakeRank {
		return SanitizeRank(fake)
	}
	return SanitizeRank(real)
}

// CSFloorInt matches C# (int)Math.Floor(double): NaN/Inf convert to int32 MinValue.
func CSFloorInt(v float64) int32 {
	if math.IsNaN(v) || math.IsInf(v, 0) {
		return math.MinInt32
	}
	return int32(math.Floor(v))
}
