package dbmcpflow

// Written out from the app: refusal texts the agent reads, and limits it hits.
const (
	keptNameTaken   = "a temporary variable of that name was supplied by the user and cannot be replaced"
	keptScopeFull   = "too many temporary variables (64 per session); ask the user to clear some in Settings > Studio MCP > Temporary variables"
	keptMaxPerScope = 64

	maskKindName            = "name"
	statementTimeoutDefault = 10
)

// The error codes the engine stream answers with.
const (
	codeQuery     = "E_QUERY"
	codeCancelled = "E_CANCELLED"
)
