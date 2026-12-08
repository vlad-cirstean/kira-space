package proto

import (
	"bytes"
	"encoding/binary"
	"errors"
	"fmt"
	"io"
	"reflect"

	"github.com/fxamacker/cbor/v2"
)

// MaxFrame is the largest frame payload in bytes.
const MaxFrame = 1 << 20

var (
	ErrFrameTooLarge = errors.New("runner proto: frame too large")
	ErrMalformed     = errors.New("runner proto: malformed frame")
)

var (
	encMode = mustEnc(cbor.EncOptions{})
	decMode = mustDec(cbor.DecOptions{
		DupMapKey:        cbor.DupMapKeyEnforcedAPF,
		MaxNestedLevels:  16,
		MaxArrayElements: 4096,
		MaxMapPairs:      256,
		IndefLength:      cbor.IndefLengthForbidden,
		TagsMd:           cbor.TagsForbidden,
	})
)

func mustEnc(o cbor.EncOptions) cbor.EncMode {
	m, err := o.EncMode()
	if err != nil {
		panic(err)
	}
	return m
}

func mustDec(o cbor.DecOptions) cbor.DecMode {
	m, err := o.DecMode()
	if err != nil {
		panic(err)
	}
	return m
}

// Marshal encodes m as one CBOR map with its registered type id under "t". m is not modified.
func Marshal(m Message) ([]byte, error) {
	v := reflect.ValueOf(m)
	if m == nil || v.Kind() != reflect.Pointer || v.IsNil() {
		return nil, fmt.Errorf("%w: %T", errNotRegistered, m)
	}
	d, ok := byType[v.Type().Elem()]
	if !ok {
		return nil, fmt.Errorf("%w: %T", errNotRegistered, m)
	}
	cp := reflect.New(d.typ)
	cp.Elem().Set(v.Elem())
	out := cp.Interface().(Message)
	out.head().T = d.id
	return encMode.Marshal(out)
}

// Unmarshal decodes one CBOR message. Unknown fields are ignored; an unregistered type id gives
// *UnknownTypeError.
func Unmarshal(b []byte) (Message, error) {
	var h Head
	if err := decMode.Unmarshal(b, &h); err != nil {
		return nil, fmt.Errorf("%w: %v", ErrMalformed, err)
	}
	if h.T == 0 {
		return nil, fmt.Errorf("%w: missing type", ErrMalformed)
	}
	d, ok := byID[h.T]
	if !ok {
		return nil, &UnknownTypeError{T: h.T}
	}
	out := reflect.New(d.typ)
	if err := decMode.Unmarshal(b, out.Interface()); err != nil {
		return nil, fmt.Errorf("%w: %v", ErrMalformed, err)
	}
	return out.Interface().(Message), nil
}

// WriteFrame writes uvarint(len) and the CBOR payload in one Write. Callers serialise writers.
func WriteFrame(w io.Writer, m Message) error {
	payload, err := Marshal(m)
	if err != nil {
		return err
	}
	if len(payload) > MaxFrame {
		return ErrFrameTooLarge
	}
	buf := make([]byte, 0, binary.MaxVarintLen32+len(payload))
	buf = binary.AppendUvarint(buf, uint64(len(payload)))
	buf = append(buf, payload...)
	_, err = w.Write(buf)
	return err
}

// ReadFrame reads one frame without reading past it, so the stream behind it can carry smux. A
// clean end of input before the first byte gives io.EOF; a cut frame gives io.ErrUnexpectedEOF.
func ReadFrame(r io.Reader) (Message, error) {
	br, ok := r.(io.ByteReader)
	if !ok {
		br = &byteReader{r: r}
	}
	n, err := binary.ReadUvarint(br)
	if err != nil {
		if errors.Is(err, io.EOF) || errors.Is(err, io.ErrUnexpectedEOF) {
			return nil, err
		}
		return nil, fmt.Errorf("%w: %v", ErrMalformed, err)
	}
	if n > MaxFrame {
		return nil, ErrFrameTooLarge
	}
	if n == 0 {
		return nil, fmt.Errorf("%w: empty frame", ErrMalformed)
	}
	// Grow with the bytes that arrive, so a lying length header costs nothing.
	var buf bytes.Buffer
	got, err := buf.ReadFrom(io.LimitReader(r, int64(n)))
	if err != nil {
		return nil, err
	}
	if got < int64(n) {
		return nil, io.ErrUnexpectedEOF
	}
	return Unmarshal(buf.Bytes())
}

type byteReader struct {
	r   io.Reader
	buf [1]byte
}

func (b *byteReader) ReadByte() (byte, error) {
	_, err := io.ReadFull(b.r, b.buf[:])
	return b.buf[0], err
}
