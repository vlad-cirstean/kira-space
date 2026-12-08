package proto

// Git message type ids (block 64-95). Each GitExec, PackStream and BridgeOpen opens its own smux
// stream, so a long git run never blocks the control stream.
const (
	TypeGitExec    uint = 64
	TypeGitResult  uint = 65
	TypePackStream uint = 66
	TypePackReady  uint = 67
	TypeBridgeOpen uint = 68
	TypeServe      uint = 69
	TypeServed     uint = 70
)

// Pack services a PackStream may run.
const (
	ServiceUploadPack  = "git-upload-pack"
	ServiceReceivePack = "git-receive-pack"
)

// RoleDesktop is the Serve role of a Kira desktop: the one link the runner opens streams to.
const RoleDesktop = "desktop"

// Limits of a GitExec answer; the frame holds both.
const (
	MaxGitStdout = 640 << 10
	MaxGitStderr = 128 << 10
	// MaxGitStdin is the largest Stdin a GitExec carries.
	MaxGitStdin = 192 << 10
)

// GitExec runs `git <Args>` in Dir on the runner host and answers one GitResult on the same
// stream. Env holds extra GIT_* variables. The runner adds no credentials and sets
// GIT_TERMINAL_PROMPT=0, so a command that needs one fails.
type GitExec struct {
	Head
	Dir       string   `cbor:"dir"`
	Args      []string `cbor:"args"`
	Stdin     []byte   `cbor:"stdin,omitempty"`
	Env       []string `cbor:"env,omitempty"`
	TimeoutMs int64    `cbor:"timeoutMs,omitempty"`
}

// GitResult answers GitExec. Output past the limits is cut and Truncated is set.
type GitResult struct {
	Head
	Code      int    `cbor:"code"`
	Stdout    []byte `cbor:"stdout,omitempty"`
	Stderr    []byte `cbor:"stderr,omitempty"`
	Truncated bool   `cbor:"truncated,omitempty"`
	TimedOut  bool   `cbor:"timedOut,omitempty"`
}

// PackStream turns its stream into the stdio of `git upload-pack <Repo>` or `git receive-pack
// <Repo>` (plain, not stateless-rpc). The answer is PackReady or Error; after PackReady the
// stream carries raw pack protocol bytes both ways, with half-close. Protocol is the client's
// GIT_PROTOCOL value, empty for protocol v0.
type PackStream struct {
	Head
	Service  string `cbor:"service"`
	Repo     string `cbor:"repo"`
	Protocol string `cbor:"protocol,omitempty"`
}

// PackReady accepts a PackStream or BridgeOpen; raw bytes follow.
type PackReady struct {
	Head
}

// BridgeOpen is sent by a process on the runner host (`kira-runner pack-bridge`, run by git's
// ext:: transport) to its daemon. The daemon opens a PackStream to the desktop for Repo (a
// desktop repository id) and relays the bytes. The answer is PackReady or Error.
type BridgeOpen struct {
	Head
	Service  string `cbor:"service"`
	Repo     string `cbor:"repo"`
	Protocol string `cbor:"protocol,omitempty"`
}

// Serve announces the sender as Role. The daemon opens its own streams (reverse pack streams,
// routed ops) only to the latest desktop link.
type Serve struct {
	Head
	Req  uint   `cbor:"id"`
	Role string `cbor:"role"`
}

// Served answers Serve once the daemon registered the link.
type Served struct {
	Head
	Req uint `cbor:"id"`
}
