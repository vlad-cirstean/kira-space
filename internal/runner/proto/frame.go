package proto

import (
	"encoding/binary"
	"errors"
	"fmt"
	"io"
	"reflect"

	"github.com/fxamacker/cbor/v2"

	"github.com/kirathecat/kira-studio/internal/lenframe"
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
	_, err = w.Write(lenframe.Append(make([]byte, 0, binary.MaxVarintLen32+len(payload)), payload))
	return err
}

// ReadFrame reads one frame without reading past it, so the stream behind it can carry smux. A
// clean end of input before the first byte gives io.EOF; a cut frame gives io.ErrUnexpectedEOF.
func ReadFrame(r io.Reader) (Message, error) {
	payload, err := lenframe.Read(r, MaxFrame)
	switch {
	case errors.Is(err, lenframe.ErrTooLarge):
		return nil, ErrFrameTooLarge
	case errors.Is(err, lenframe.ErrMalformed):
		return nil, fmt.Errorf("%w: %w", ErrMalformed, err)
	case err != nil:
		return nil, err
	}
	return Unmarshal(payload)
}
