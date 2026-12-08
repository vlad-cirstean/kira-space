package proto

// Stop message type ids (block 100-101).
const (
	TypeStopAll    uint = 100
	TypeStoppedAll uint = 101
)

// Grace bounds of StopAll.
const (
	DefaultStopGraceMs uint32 = 3000
	MaxStopGraceMs     uint32 = 30000
)

// StopAll hangs up every running session, kills those still running after GraceMs (0 means
// DefaultStopGraceMs), and answers StoppedAll. Exit then closes the daemon. It owns its stream:
// a stop takes seconds and must not hold the stream that carries Input.
type StopAll struct {
	Head
	Req     uint   `cbor:"id"`
	GraceMs uint32 `cbor:"graceMs,omitempty"`
	Exit    bool   `cbor:"exit,omitempty"`
}

// StoppedAll answers StopAll with the ids of the sessions that were running when it started.
type StoppedAll struct {
	Head
	Req      uint     `cbor:"id"`
	Sessions []string `cbor:"sessions"`
}
