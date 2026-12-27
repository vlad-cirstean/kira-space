// Package sidecar serves the app backend to the desktop shell over stdin and stdout. The frame
// format is in docs/architecture/gpui-backend.md.
package sidecar

import (
	"encoding/binary"
	"fmt"
	"io"

	"github.com/kirathecat/kira-studio/internal/lenframe"
)

// Protocol is the frame protocol version each side sends in its hello.
const Protocol = 1

// MaxChunk is the largest payload of one frame.
const MaxChunk = 64 << 10

// maxBody is lane, id and payload.
const maxBody = 1 + binary.MaxVarintLen64 + MaxChunk

const moreFlag = 0x80

type Lane byte

const (
	LaneControl Lane = iota
	LaneEvent
	LaneHost
	LaneEngine
	LaneGitGraph
)

// Frame is one chunk of the message (Lane, ID). More marks all chunks but the last.
type Frame struct {
	Lane    Lane
	More    bool
	ID      uint64
	Payload []byte
}

// AppendFrame appends f's wire bytes to dst.
func AppendFrame(dst []byte, f Frame) ([]byte, error) {
	if f.Lane > LaneGitGraph {
		return dst, fmt.Errorf("%w: lane %d", lenframe.ErrMalformed, f.Lane)
	}
	if len(f.Payload) > MaxChunk {
		return dst, lenframe.ErrTooLarge
	}
	lane := byte(f.Lane)
	if f.More {
		lane |= moreFlag
	}
	var id [binary.MaxVarintLen64]byte
	n := binary.PutUvarint(id[:], f.ID)
	return lenframe.Append(dst, []byte{lane}, id[:n], f.Payload), nil
}

// ReadFrame reads one frame. It returns io.EOF on a clean end, io.ErrUnexpectedEOF on a cut frame
// and an error wrapping lenframe.ErrMalformed or lenframe.ErrTooLarge on a bad one.
func ReadFrame(r io.Reader) (Frame, error) {
	body, err := lenframe.Read(r, maxBody)
	if err != nil {
		return Frame{}, err
	}
	lane := Lane(body[0] &^ moreFlag)
	if lane > LaneGitGraph {
		return Frame{}, fmt.Errorf("%w: lane %d", lenframe.ErrMalformed, lane)
	}
	id, n := binary.Uvarint(body[1:])
	if n <= 0 {
		return Frame{}, fmt.Errorf("%w: bad frame id", lenframe.ErrMalformed)
	}
	payload := body[1+n:]
	if len(payload) > MaxChunk {
		return Frame{}, lenframe.ErrTooLarge
	}
	return Frame{Lane: lane, More: body[0]&moreFlag != 0, ID: id, Payload: payload}, nil
}
