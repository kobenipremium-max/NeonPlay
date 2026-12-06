package matchudp

import (
	"encoding/binary"
	"errors"
	"math"
	"sync"
)

var ErrShortPacket = errors.New("packet buffer underflow")

var writerPool = sync.Pool{
	New: func() any {
		return &Writer{buf: make([]byte, 0, 256)}
	},
}

// Writer writes little-endian binary fields mirroring Plugin.Core BaseServerPacket.
type Writer struct {
	buf []byte
}

func NewWriter(initialCap int) *Writer {
	if initialCap <= 0 {
		initialCap = 64
	}
	return &Writer{buf: make([]byte, 0, initialCap)}
}

func AcquireWriter(minCap int) *Writer {
	w := writerPool.Get().(*Writer)
	if cap(w.buf) < minCap {
		w.buf = make([]byte, 0, minCap)
	} else {
		w.buf = w.buf[:0]
	}
	return w
}

func ReleaseWriter(w *Writer) {
	if w == nil || cap(w.buf) > 8192 {
		return
	}
	w.buf = w.buf[:0]
	writerPool.Put(w)
}

func (w *Writer) Reset() { w.buf = w.buf[:0] }

func (w *Writer) RawBytes() []byte { return w.buf }

func (w *Writer) Len() int { return len(w.buf) }

func (w *Writer) Truncate(n int) {
	if n >= 0 && n <= len(w.buf) {
		w.buf = w.buf[:n]
	}
}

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

func (w *Writer) Bytes() []byte {
	out := make([]byte, len(w.buf))
	copy(out, w.buf)
	return out
}

// Reader reads little-endian fields strictly (returning errors on underflow).
type Reader struct {
	data []byte
	pos  int
}

func NewReader(data []byte) *Reader {
	return &Reader{data: data}
}

func (r *Reader) Remaining() int { return len(r.data) - r.pos }
func (r *Reader) Pos() int       { return r.pos }
func (r *Reader) SetPos(p int)   { r.pos = p }

func (r *Reader) need(n int) error {
	if n < 0 || r.pos+n > len(r.data) {
		return ErrShortPacket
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

func (r *Reader) ReadT() (float32, error) {
	v, err := r.ReadD()
	if err != nil {
		return 0, err
	}
	return math.Float32frombits(v), nil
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
