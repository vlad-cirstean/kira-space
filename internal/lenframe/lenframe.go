// Package lenframe is uvarint length-prefixed framing: uvarint(length), then length bytes. The
// runner protocol and the desktop sidecar each put their own encoding inside. Stdlib only.
package lenframe

import (
	"bytes"
	"encoding/binary"
	"errors"
	"fmt"
	"io"
)

var (
	ErrTooLarge  = errors.New("lenframe: frame too large")
	ErrMalformed = errors.New("lenframe: malformed frame")
)

// Append appends one frame whose body is the parts in order.
func Append(dst []byte, parts ...[]byte) []byte {
	n := 0
	for _, p := range parts {
		n += len(p)
	}
	dst = binary.AppendUvarint(dst, uint64(n))
	for _, p := range parts {
		dst = append(dst, p...)
	}
	return dst
}

// Read returns the body of the next frame, of 1 to limit bytes, without reading past it. A clean
// end of input before the first byte gives io.EOF; a cut frame gives io.ErrUnexpectedEOF.
func Read(r io.Reader, limit int) ([]byte, error) {
	br, ok := r.(io.ByteReader)
	if !ok {
		br = &byteReader{r: r}
	}
	n, err := binary.ReadUvarint(br)
	if err != nil {
		if errors.Is(err, io.EOF) || errors.Is(err, io.ErrUnexpectedEOF) {
			return nil, err
		}
		return nil, fmt.Errorf("%w: %w", ErrMalformed, err)
	}
	if n > uint64(limit) {
		return nil, ErrTooLarge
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
	return buf.Bytes(), nil
}

type byteReader struct {
	r   io.Reader
	buf [1]byte
}

func (b *byteReader) ReadByte() (byte, error) {
	_, err := io.ReadFull(b.r, b.buf[:])
	return b.buf[0], err
}
