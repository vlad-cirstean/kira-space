package proto

import "fmt"

// Record payloads. The journal treats them as opaque bytes; the daemon encodes and the client
// decodes with Encode and Decode. Output payloads are raw PTY bytes and need no wrapper. At is
// Unix milliseconds for display only, never for order.

// LinePayload is one stdout or stderr line of a pipe session. A line over MaxLine bytes is split
// into chunks, all but the last with Partial set.
type LinePayload struct {
	Stream  uint8  `cbor:"s"`
	Partial bool   `cbor:"p,omitempty"`
	Text    []byte `cbor:"x"`
	At      int64  `cbor:"at"`
}

// MaxLine is the longest line chunk in one record.
const MaxLine = 64 << 10

// HookPayload is one hook event: the raw body and the terminal it came from.
type HookPayload struct {
	Terminal string `cbor:"term"`
	Body     []byte `cbor:"body"`
	At       int64  `cbor:"at"`
}

// MaxHookBody bounds a hook body so its Record frame fits MaxFrame.
const MaxHookBody = MaxFrame - 4<<10

// ExitPayload ends a session. Code is the exit status, -1 when a signal ended the child. Lost
// means the runner restarted and the child's fate is unknown.
type ExitPayload struct {
	Code   int   `cbor:"code"`
	Signal int   `cbor:"sig,omitempty"`
	Lost   bool  `cbor:"lost,omitempty"`
	At     int64 `cbor:"at"`
}

// MetaPayload records a spawn (with the spec digest) or a PTY resize.
type MetaPayload struct {
	Op     string `cbor:"op"`
	Cols   uint16 `cbor:"cols,omitempty"`
	Rows   uint16 `cbor:"rows,omitempty"`
	Mode   string `cbor:"mode,omitempty"`
	Digest string `cbor:"digest,omitempty"`
	At     int64  `cbor:"at"`
}

// Encode encodes a payload struct.
func Encode(v any) ([]byte, error) { return encMode.Marshal(v) }

// Decode decodes a payload struct with the protocol's decode limits.
func Decode(b []byte, v any) error {
	if err := decMode.Unmarshal(b, v); err != nil {
		return fmt.Errorf("%w: %v", ErrMalformed, err)
	}
	return nil
}
