package model

import "sort"

// ConnectionFields is the shape Insert/Update accept and ConnectionSummary embeds; the type
// enforces no `password` field.
type ConnectionFields struct {
	Name     string  `json:"name"`
	Kind     string  `json:"kind"`
	Color    string  `json:"color"`
	Mode     string  `json:"mode"`
	ReadOnly bool    `json:"readOnly"`
	Host     *string `json:"host"`
	Port     *int    `json:"port"`
	Database *string `json:"database"`
	Username *string `json:"username"`
	// URI is input-only: the column holds ciphertext never selected, so it is nil on output;
	// SecretsRepo.GetURI and Service.Reveal read it.
	URI               *string        `json:"uri"`
	Options           map[string]any `json:"options"`
	Preconnect        *string        `json:"preconnect"`
	PreconnectSidecar bool           `json:"preconnectSidecar"`
	// Seconds to wait after the script starts before the first connect attempt; 0 = off.
	PreconnectDelaySec int `json:"preconnectDelaySec"`
	// A first-class column, not an options_json key; see the migration comment.
	AutoExplain bool `json:"autoExplain"`
	// Commands per second this connection is paced to; 0 = unlimited; first-class column, see the
	// migration.
	ThrottlePerSec float64 `json:"throttlePerSec"`
	// Estimated row count that triggers an explain warning and refuses agent queries; 0 = app
	// default (advanced.expensiveQueryRows).
	ExplainThresholdRows int `json:"explainThresholdRows"`
	// Exposes this connection to the local DB MCP server; deny by default; first-class column, see
	// the migration.
	McpEnabled bool `json:"mcpEnabled"`
	// McpHeld says MCP is off because the file has mask rules on a kind without masking; derived
	// from the file, never written into it.
	McpHeld bool `json:"mcpHeld,omitempty"`
	// M2: free-text "what this DB is for", passed to an AI client as connection metadata; never
	// interpreted by this app.
	McpDescription string `json:"mcpDescription"`
	// M2: per-operation MCP permission, one of deny/allow/prompt; enforced only on run_query, the
	// human console follows ReadOnly.
	McpReadMode  string `json:"mcpReadMode"`
	McpWriteMode string `json:"mcpWriteMode"`
	McpDdlMode   string `json:"mcpDdlMode"`
	// permission for browse_table, one of inherit/deny/allow/prompt; inherit follows McpReadMode.
	McpMaskedMode string `json:"mcpMaskedMode"`
	// Separate from AutoExplain (this app's console): one switch cannot mean both; see the
	// migration comment.
	McpAutoExplain bool `json:"mcpAutoExplain"`
	// Result review per mode on the DB MCP path: inherit (app setting), review (hold), send
	// (never).
	McpReview McpReview `json:"mcpReview"`
	// McpStatementTimeoutSec bounds each agent statement in seconds, 0 off; a column, as options or
	// a URI must not set a safety limit.
	McpStatementTimeoutSec int `json:"mcpStatementTimeoutSec"`
	// MCP-allowed relations as tableref entries: nil = all including later ones; non-nil = exactly
	// those; unused for redis, kafka, s3, sqs.
	McpTables []string `json:"mcpTables" genwire:"nullable"`
	// Column review is on: unmasked, unreviewed columns are withheld from MCP results; the list
	// lives in repos.MaskReviewRepo.
	MaskReviewOn bool `json:"maskReviewOn"`
}

// ConnectionSummary mirrors packages/shared/domain/connection.ts's connectionSummarySchema.
type ConnectionSummary struct {
	ID string `json:"id"`
	ConnectionFields
	// File is the name of the connection's config file in the connections folder.
	File string `json:"file"`
	// McpQueriesHeld says the upgrade turned the query modes off on this restricted connection.
	McpQueriesHeld bool   `json:"mcpQueriesHeld,omitempty"`
	SortOrder      int    `json:"sortOrder"`
	CreatedAt      string `json:"createdAt"`
	UpdatedAt      string `json:"updatedAt"`
}

// ConnectionState is the in-memory connection state the connections service keeps.
type ConnectionState struct {
	ConnectionID  string  `json:"connectionId"`
	Status        string  `json:"status"`
	ServerVersion *string `json:"serverVersion"`
	Error         *string `json:"error"`
	Since         int64   `json:"since"`
	Caps          any     `json:"caps"`
}

// connectionKinds mirrors connection.ts's connectionKindSchema — all v1 kinds.
var connectionKinds = map[string]bool{
	"postgres": true, "mariadb": true, "mysql": true, "sqlite": true, "clickhouse": true,
	"mongodb": true, "redis": true, "kafka": true, "sqs": true, "s3": true,
}

// ConnectionKinds lists every connection kind, sorted.
func ConnectionKinds() []string { return sortedKeys(connectionKinds) }

func sortedKeys[K ~string](m map[K]bool) []string {
	out := make([]string, 0, len(m))
	for k := range m {
		out = append(out, string(k))
	}
	sort.Strings(out)
	return out
}

// ValidConnectionKind mirrors connection.ts's connectionKindSchema.
func ValidConnectionKind(v string) bool { return connectionKinds[v] }

// ValidConnectionMode mirrors connection.ts's connectionModeSchema.
func ValidConnectionMode(v string) bool { return v == "fields" || v == "uri" }

// mcpPermissionModes mirrors connection.ts's mcpPermissionModeSchema.
var mcpPermissionModes = map[string]bool{"deny": true, "allow": true, "prompt": true}

// ValidMcpPermissionMode mirrors connection.ts's mcpPermissionModeSchema (M2).
func ValidMcpPermissionMode(v string) bool { return mcpPermissionModes[v] }

// McpMaskedInherit is the masked-read value that follows the read permission.
const McpMaskedInherit = "inherit"

// ValidMcpMaskedMode reports whether v is a masked-read permission: a permission word or inherit.
func ValidMcpMaskedMode(v string) bool { return v == McpMaskedInherit || mcpPermissionModes[v] }

// Statement timeout bounds; mirrors connection.ts's CONNECTION_MCP_STATEMENT_TIMEOUT.
const (
	McpStatementTimeoutDefault = 10
	McpStatementTimeoutMax     = 3600
)

// Bounds of the expensive-query row threshold, shared by the app setting and per-connection
// override.
const (
	ExplainThresholdRowsMin = 1_000
	ExplainThresholdRowsMax = 1_000_000_000
)

// ValidExplainThresholdRows reports whether v is 0 (app default) or within the bounds.
func ValidExplainThresholdRows(v int) bool {
	return v == 0 || (v >= ExplainThresholdRowsMin && v <= ExplainThresholdRowsMax)
}

// ValidMcpStatementTimeout reports whether v is 0 (off) or a whole number of seconds up to the max.
func ValidMcpStatementTimeout(v int) bool { return v >= 0 && v <= McpStatementTimeoutMax }

// mcpReviewResultsValues mirrors connection.ts's mcpReviewResultsSchema.
var mcpReviewResultsValues = map[string]bool{"inherit": true, "review": true, "send": true}

// McpReview is the result review setting of each MCP mode.
type McpReview struct {
	Read  string `json:"read"`
	Write string `json:"write"`
	Ddl   string `json:"ddl"`
	// Masked is browse_table's review.
	Masked string `json:"masked"`
}

// For returns the setting of mode (read, write, ddl or masked); an unknown mode is inherit.
func (r McpReview) For(mode string) string {
	switch mode {
	case "read":
		return r.Read
	case "write":
		return r.Write
	case "ddl":
		return r.Ddl
	case "masked":
		return r.Masked
	}
	return "inherit"
}

// ValidMcpReviewResults mirrors connection.ts's mcpReviewResultsSchema.
func ValidMcpReviewResults(v string) bool { return mcpReviewResultsValues[v] }
