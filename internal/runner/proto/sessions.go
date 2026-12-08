package proto

import (
	"crypto/sha256"
	"encoding/hex"
)

// Session message type ids.
const (
	TypeSpawn       uint = 16
	TypeSpawned     uint = 17
	TypeAttach      uint = 18
	TypeDetach      uint = 19
	TypeAck         uint = 20
	TypeInput       uint = 21
	TypeResize      uint = 22
	TypeSignal      uint = 23
	TypeList        uint = 24
	TypeSessionList uint = 25
	TypeRecord      uint = 26
	TypeDetached    uint = 27
)

// Session modes.
const (
	ModePTY  = "pty"  // interactive agent on a pseudo-terminal
	ModePipe = "pipe" // headless agent: stdin, stdout lines, stderr lines
)

// Detached reasons.
const (
	DetachSuperseded = "superseded" // a newer Attach for the same session won
	DetachExited     = "exited"     // every record up to and including exit was sent
	DetachAhead      = "ahead"      // FromSeq is past the journal, so the client view is not ours
)

// Stream ids in a LinePayload.
const (
	StreamStdout uint8 = 1
	StreamStderr uint8 = 2
)

// Meta ops in a MetaPayload.
const (
	MetaSpawn  = "spawn"
	MetaResize = "resize"
)

// Session tag kinds. An empty kind is shown as other.
const (
	TagAgent  = "agent"
	TagRun    = "run"
	TagScript = "script"
)

// Tag says what a session is for, so a listing can tell work apart without the desktop's help.
type Tag struct {
	Kind  string `cbor:"kind"`
	Owner string `cbor:"owner,omitempty"` // the desktop's id for the work: agent terminal, run, script
	Title string `cbor:"title,omitempty"`
}

// SpawnSpec describes one agent child. Env nil means the daemon's user environment (login shell
// resolved). Spawning an existing session id with the same spec is a no-op, so a retried Spawn
// never starts a second child.
type SpawnSpec struct {
	Session string   `cbor:"session"`
	Mode    string   `cbor:"mode"`
	Argv    []string `cbor:"argv"`
	Env     []string `cbor:"env,omitempty"`
	// AddEnv is appended to the environment the child gets: the daemon's own base (Env nil) or Env.
	AddEnv     []string `cbor:"addEnv,omitempty"`
	Dir        string   `cbor:"dir,omitempty"`
	Cols       uint16   `cbor:"cols,omitempty"`
	Rows       uint16   `cbor:"rows,omitempty"`
	Stdin      []byte   `cbor:"stdin,omitempty"` // pipe: written at start
	CloseStdin bool     `cbor:"closeStdin,omitempty"`
	Tag        Tag      `cbor:"tag,omitzero"`
}

// Digest identifies the spec without exposing its environment.
func (s SpawnSpec) Digest() string {
	b, err := encMode.Marshal(s)
	if err != nil {
		panic(err) // plain struct of strings and ints: cannot fail
	}
	sum := sha256.Sum256(b)
	return hex.EncodeToString(sum[:8])
}

// Spawn starts a session. Req pairs the Spawned or Error answer.
type Spawn struct {
	Head
	Req uint `cbor:"id"`
	SpawnSpec
}

// Spawned answers Spawn. Created is false when the session already existed.
type Spawned struct {
	Head
	Req     uint   `cbor:"id"`
	Session string `cbor:"session"`
	Created bool   `cbor:"created"`
	LastSeq uint64 `cbor:"lastSeq"`
	// Pid is the child's pid on the runner's host, 0 once it exited.
	Pid int `cbor:"pid,omitempty"`
}

// Attach opens a record stream from FromSeq. A second Attach for the session supersedes the first.
// Owner names the client instance and Gen counts its links: an Attach from a link older than the
// one holding the session is stale (it was delayed past a reconnect) and never supersedes. Both
// are zero from a client that sends none.
type Attach struct {
	Head
	Session string `cbor:"session"`
	FromSeq uint64 `cbor:"fromSeq"`
	Owner   string `cbor:"owner,omitempty"`
	Gen     uint64 `cbor:"gen,omitempty"`
}

// Detach ends an Attach stream from the client side.
type Detach struct {
	Head
	Session string `cbor:"session"`
}

// Ack reports the highest seq the client applied and persisted.
type Ack struct {
	Head
	Session string `cbor:"session"`
	Seq     uint64 `cbor:"seq"`
}

// Input writes to the child's terminal or stdin. EOF closes a pipe session's stdin.
type Input struct {
	Head
	Session string `cbor:"session"`
	Data    []byte `cbor:"data,omitempty"`
	EOF     bool   `cbor:"eof,omitempty"`
}

// Resize sets a PTY session's window size.
type Resize struct {
	Head
	Session string `cbor:"session"`
	Cols    uint16 `cbor:"cols"`
	Rows    uint16 `cbor:"rows"`
}

// Signal sends Sig to the session's process group.
type Signal struct {
	Head
	Session string `cbor:"session"`
	Sig     int    `cbor:"sig"`
}

// List asks for every session the runner holds.
type List struct {
	Head
	Req uint `cbor:"id"`
}

// SessionInfo is one session in a SessionList. Exit is set once the child ended.
type SessionInfo struct {
	Session string       `cbor:"session"`
	Mode    string       `cbor:"mode"`
	Running bool         `cbor:"running"`
	LastSeq uint64       `cbor:"lastSeq"`
	Acked   uint64       `cbor:"acked"`
	Paused  bool         `cbor:"paused,omitempty"` // journal disk full, child blocked
	Exit    *ExitPayload `cbor:"exit,omitempty"`
	// Tag, Pid and StartMs come from daemons that know them; older ones omit all three.
	Tag     Tag   `cbor:"tag,omitzero"`
	Pid     int   `cbor:"pid,omitempty"` // child pid on the runner's host, only while running
	StartMs int64 `cbor:"startMs,omitempty"`
}

// SessionList answers List.
type SessionList struct {
	Head
	Req      uint          `cbor:"id"`
	Sessions []SessionInfo `cbor:"sessions"`
}

// Record is one journal record on an Attach stream. Kind is journal.Kind; Payload is the
// session payload (raw PTY bytes for output, an encoded payload struct for the others).
type Record struct {
	Head
	Session string `cbor:"session"`
	Kind    uint8  `cbor:"kind"`
	Seq     uint64 `cbor:"seq"`
	Payload []byte `cbor:"payload,omitempty"`
}

// Detached is the last frame on an Attach stream; the stream closes after it.
type Detached struct {
	Head
	Session string `cbor:"session"`
	Reason  string `cbor:"reason"`
}
