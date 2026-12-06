package matchudp

// CRYPTO mirrors Plugin.Core/Utility/Bitwise.CRYPTO.
var CRYPTO = [3]int{29890, 32759, 1360}

// SessionShift computes (sessionId + CRYPTO[0]) % 7 + 1.
func SessionShift(sessionID int) int {
	return ((sessionID + CRYPTO[0]) % 7) + 1
}

// BitwiseEncryptInPlace rotates the buffer left by shift bits (1..7) in place.
func BitwiseEncryptInPlace(r []byte, shift int) {
	if len(r) == 0 {
		return
	}
	first := r[0]
	s := uint(shift)
	inv := uint(8 - shift)
	for i := 0; i < len(r)-1; i++ {
		r[i] = (r[i+1] >> inv) | (r[i] << s)
	}
	r[len(r)-1] = (first >> inv) | (r[len(r)-1] << s)
}

// BitwiseDecryptInPlace rotates the buffer right by shift bits (1..7) in place.
func BitwiseDecryptInPlace(r []byte, shift int) {
	if len(r) == 0 {
		return
	}
	last := r[len(r)-1]
	s := uint(shift)
	inv := uint(8 - shift)
	for i := len(r) - 1; i > 0; i-- {
		r[i] = (r[i-1] << inv) | (r[i] >> s)
	}
	r[0] = (last << inv) | (r[0] >> s)
}

// BitwiseEncrypt rotates the entire buffer left by shift bits (1..7).
func BitwiseEncrypt(data []byte, shift int) []byte {
	if len(data) == 0 {
		return []byte{}
	}
	r := make([]byte, len(data))
	copy(r, data)
	BitwiseEncryptInPlace(r, shift)
	return r
}

// BitwiseDecrypt rotates the entire buffer right by shift bits (1..7).
func BitwiseDecrypt(data []byte, shift int) []byte {
	if len(data) == 0 {
		return []byte{}
	}
	r := make([]byte, len(data))
	copy(r, data)
	BitwiseDecryptInPlace(r, shift)
	return r
}
