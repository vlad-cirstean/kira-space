package proto

// Hook relay messages. Hook records themselves travel as ordinary Record frames (KindHook).
const (
	TypeHookReply    uint = 28
	TypeHookEnv      uint = 29
	TypeHookEnvReply uint = 30
	TypeForget       uint = 31
	TypeForgotten    uint = 32
)

// Error codes the daemon answers control requests with.
const (
	CodeNoSession  = "noSession"
	CodeConflict   = "conflict"
	CodeBadRequest = "badRequest"
	CodeExited     = "exited"
	CodeInternal   = "internal"
)

// HookReply is the desktop's answer to a decision hook: Body is the HTTP response body the hook
// shim hands back to the agent. Seq is the hook record's seq in Session's journal.
type HookReply struct {
	Head
	Session string `cbor:"session"`
	Seq     uint64 `cbor:"seq"`
	Body    []byte `cbor:"body"`
}

// HookEnv asks where agents reach the daemon's hook endpoint.
type HookEnv struct {
	Head
	Req uint `cbor:"id"`
}

// HookEnvReply carries what the agent environment needs: KIRA_AGENT_HOOK_SOCKET and
// KIRA_AGENT_HOOK_TOKEN.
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
