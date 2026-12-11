package proto

// Hook relay messages. Hook records themselves travel as ordinary Record frames (KindHook).
const (
	TypeHookReply    uint = 28
	TypeHookEnv      uint = 29
	TypeHookEnvReply uint = 30
	TypeForget       uint = 31
	TypeForgotten    uint = 32
	TypeDebug        uint = 33
	TypeDebugInfo    uint = 34
)

// Error codes the daemon answers control requests with.
const (
	CodeNoSession  = "noSession"
	CodeConflict   = "conflict"
	CodeBadRequest = "badRequest"
	CodeExited     = "exited"
	CodeInternal   = "internal"
	// CodeUnavailable: the peer a request needs (the desktop link) is not there.
	CodeUnavailable = "unavailable"
)

// HookReply is the desktop's answer to a decision hook: Body is the HTTP response body the hook
// shim hands back to the agent. Seq is the hook record's seq in Session's journal.
type HookReply struct {
	Head
	Session string `cbor:"session"`
	Seq     uint64 `cbor:"seq"`
	Body    []byte `cbor:"body"`
}

// HookEnv asks where agents reach the daemon's hook endpoint, for the agent of Terminal.
type HookEnv struct {
	Head
	Req      uint   `cbor:"id"`
	Terminal string `cbor:"terminal"`
}

// HookEnvReply carries what the agent environment needs: KIRA_AGENT_HOOK_SOCKET and
// KIRA_AGENT_HOOK_TOKEN. The token authenticates hooks for the asked Terminal only.
type HookEnvReply struct {
	Head
	Req    uint   `cbor:"id"`
	Socket string `cbor:"socket"`
	Token  string `cbor:"token"`
}

// Forget deletes an exited session and its journal. The desktop sends it once it applied the exit.
// A running session answers Error{conflict}.
type Forget struct {
	Head
	Req     uint   `cbor:"id"`
	Session string `cbor:"session"`
}

// Forgotten answers Forget.
type Forgotten struct {
	Head
	Req uint `cbor:"id"`
}

// Debug asks a daemon started with KIRA_RUNNER_DEBUG=1 for its resource counts; any other daemon
// answers Error{unsupported}. The fault suite uses it to check for leaks.
type Debug struct {
	Head
	Req uint `cbor:"id"`
}

// DebugInfo answers Debug.
type DebugInfo struct {
	Head
	Req        uint `cbor:"id"`
	Goroutines int  `cbor:"goroutines"`
	FDs        int  `cbor:"fds"`
	Sessions   int  `cbor:"sessions"`
	Live       int  `cbor:"live"`
}
