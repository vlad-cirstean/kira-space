package door

// Values both sides name. A drift would fail with no error, so each has this one home.
const (
	// SessionServerName is the MCP server of an agent session. It differs from the external
	// "kira-studio" so a user-scope registration never shadows it.
	SessionServerName = "kira-studio-session"

	// ChannelDbAudit tells the windows that a task's database audit trail changed.
	ChannelDbAudit = "kira:adetask:dbAudit"

	// DefaultExpensiveQueryRows is the expensive query setting's default.
	DefaultExpensiveQueryRows = 100_000
)

// The approval kinds the block raises.
const (
	ApprovalDbQuery      = "db.query"
	ApprovalDbResponse   = "db.response"
	ApprovalDbExemption  = "db.exemption"
	ApprovalScriptRun    = "script.run"
	ApprovalExecRun      = "exec.run"
	ApprovalExecResponse = "exec.response"
)

// The values of GitCommand.Op.
const (
	GitOpRead       = "read"
	GitOpFetch      = "fetch"
	GitOpPull       = "pull"
	GitOpPush       = "push"
	GitOpPushDelete = "push.rm"
	GitOpClone      = "clone"
)
