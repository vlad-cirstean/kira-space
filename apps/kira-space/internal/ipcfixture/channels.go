// Package ipcfixture is the Go successor to tests/ipc/'s TypeScript fixture generator.
package ipcfixture

// The six IPC channels every committed fixture needs ( (a)) — grepped verbatim from
// packages/shared/protocol/ipc.ts's IPC map, never inferred from the TypeScript identifier
// (CLAUDE.md's - finding: ENGINE_OP.configureCache is 'cache:configure', not
// 'engine:configure-cache').
const (
	channelConnectionsList    = "kira:connections:list"
	channelConnectionsStates  = "kira:connections:states"
	channelConnectionsConnect = "kira:connections:connect"
	channelTreeChildren       = "kira:tree:children"
	channelTreeDescribe       = "kira:tree:describe"
	channelTreeDefinition     = "kira:tree:definition"
	channelOpsRecent          = "kira:oplog:recent"
	channelOpsCancel          = "kira:oplog:cancel"
)

// The two DATA_OP values every committed fixture needs, from packages/shared/protocol/dataOps.ts's
// DATA_OP map — same discipline as the channel constants above.
const (
	dataOpRead       = "data:read"
	dataOpCount      = "data:count"
	dataOpExecute    = "data:execute"
	dataOpMutate     = "data:mutate"
	dataOpInvalidate = "data:invalidate"
)
