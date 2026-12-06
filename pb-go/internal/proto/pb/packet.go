package pb

import (
	"encoding/binary"
	"errors"
	"math"
	"strings"
	"unicode/utf16"
)

var ErrUnderflow = errors.New("pb packet underflow")

type Writer struct {
	buf []byte
}

func NewWriter(initialCap int) *Writer {
	if initialCap <= 0 {
		initialCap = 64
	}
	return &Writer{buf: make([]byte, 0, initialCap)}
}

func (w *Writer) Len() int { return len(w.buf) }

func (w *Writer) WriteC(v uint8) *Writer {
	w.buf = append(w.buf, v)
	return w
}

func (w *Writer) WriteH(v uint16) *Writer {
	w.buf = binary.LittleEndian.AppendUint16(w.buf, v)
	return w
}

func (w *Writer) WriteI16(v int16) *Writer {
	return w.WriteH(uint16(v))
}

func (w *Writer) WriteD(v uint32) *Writer {
	w.buf = binary.LittleEndian.AppendUint32(w.buf, v)
	return w
}

func (w *Writer) WriteI32(v int32) *Writer {
	return w.WriteD(uint32(v))
}

func (w *Writer) WriteQ(v uint64) *Writer {
	w.buf = binary.LittleEndian.AppendUint64(w.buf, v)
	return w
}

func (w *Writer) WriteI64(v int64) *Writer {
	return w.WriteQ(uint64(v))
}

func (w *Writer) WriteT(v float32) *Writer {
	return w.WriteD(math.Float32bits(v))
}

func (w *Writer) WriteB(b []byte) *Writer {
	w.buf = append(w.buf, b...)
	return w
}

func (w *Writer) Zeros(n int) *Writer {
	for i := 0; i < n; i++ {
		w.buf = append(w.buf, 0)
	}
	return w
}

// WriteS writes UTF-8 bytes zero-padded (or truncated) to count bytes.
func (w *Writer) WriteS(text string, count int) *Writer {
	b := []byte(text)
	if len(b) > count {
		b = b[:count]
	}
	w.WriteB(b)
	return w.Zeros(count - len(b))
}

// WriteU writes UTF-16LE bytes zero-padded to count bytes.
func (w *Writer) WriteU(text string, count int) *Writer {
	out := make([]byte, count)
	u := utf16.Encode([]rune(text))
	for i := 0; i < len(u) && i*2+1 < count; i++ {
		out[i*2] = byte(u[i])
		out[i*2+1] = byte(u[i] >> 8)
	}
	return w.WriteB(out)
}

func (w *Writer) Bytes() []byte {
	out := make([]byte, len(w.buf))
	copy(out, w.buf)
	return out
}

type Reader struct {
	data []byte
	pos  int
}

func NewReader(data []byte, offset ...int) *Reader {
	off := 0
	if len(offset) > 0 {
		off = offset[0]
	}
	return &Reader{data: data, pos: off}
}

func (r *Reader) Remaining() int { return len(r.data) - r.pos }
func (r *Reader) Pos() int       { return r.pos }
func (r *Reader) SetPos(p int)   { r.pos = p }

func (r *Reader) need(n int) error {
	if n < 0 || r.pos+n > len(r.data) {
		return ErrUnderflow
	}
	return nil
}

func (r *Reader) ReadC() (uint8, error) {
	if err := r.need(1); err != nil {
		return 0, err
	}
	v := r.data[r.pos]
	r.pos++
	return v, nil
}

func (r *Reader) ReadH() (uint16, error) {
	if err := r.need(2); err != nil {
		return 0, err
	}
	v := binary.LittleEndian.Uint16(r.data[r.pos : r.pos+2])
	r.pos += 2
	return v, nil
}

func (r *Reader) ReadD() (uint32, error) {
	if err := r.need(4); err != nil {
		return 0, err
	}
	v := binary.LittleEndian.Uint32(r.data[r.pos : r.pos+4])
	r.pos += 4
	return v, nil
}

func (r *Reader) ReadSignedD() (int32, error) {
	v, err := r.ReadD()
	return int32(v), err
}

func (r *Reader) ReadT() (float32, error) {
	v, err := r.ReadD()
	if err != nil {
		return 0, err
	}
	return math.Float32frombits(v), nil
}

func (r *Reader) ReadQ() (int64, error) {
	if err := r.need(8); err != nil {
		return 0, err
	}
	v := binary.LittleEndian.Uint64(r.data[r.pos : r.pos+8])
	r.pos += 8
	return int64(v), nil
}

func (r *Reader) ReadB(n int) ([]byte, error) {
	if err := r.need(n); err != nil {
		return nil, err
	}
	out := make([]byte, n)
	copy(out, r.data[r.pos:r.pos+n])
	r.pos += n
	return out, nil
}

func (r *Reader) Skip(n int) error {
	if err := r.need(n); err != nil {
		return err
	}
	r.pos += n
	return nil
}

func (r *Reader) ReadS(n int) (string, error) {
	b, err := r.ReadB(n)
	if err != nil {
		return "", err
	}
	if z := strings.IndexByte(string(b), 0); z >= 0 {
		return string(b[:z]), nil
	}
	return string(b), nil
}

func (r *Reader) ReadU(n int) (string, error) {
	b, err := r.ReadB(n)
	if err != nil {
		return "", err
	}
	u := make([]uint16, 0, len(b)/2)
	for i := 0; i+1 < len(b); i += 2 {
		c := binary.LittleEndian.Uint16(b[i : i+2])
		if c == 0 {
			break
		}
		u = append(u, c)
	}
	return string(utf16.Decode(u)), nil
}
