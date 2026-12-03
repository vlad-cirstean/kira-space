// Package queryplan is the app's one EXPLAIN normalizer: the console (ConsoleService.Explain), dbmcp's
// explain_query and the expensive-query gate compose, run and parse through it. Every function is pure data
// transformation over the page each dialect's EXPLAIN returns, so it imports only internal/page, stdlib and
// i18n (never dbmcp or adapters). testdata/*.{input,expected}.json pins the parsers (parse_test.go).
package queryplan

// CostUnit is the unit a dialect's native cost is reported in, never compared across dialects (MariaDB's and MySQL's
// `cost` disagree by three orders of magnitude).
type CostUnit string

const (
	CostUnitPostgresPlanner CostUnit = "postgres-planner"
	CostUnitMysqlCost       CostUnit = "mysql-cost"
	CostUnitMariadbCost     CostUnit = "mariadb-cost"
	CostUnitNone            CostUnit = "none"
)

// Issue is one finding on a node or on the whole plan.
type Issue struct {
	Severity string `json:"severity"` // "warn" | "info"
	Code     string `json:"code"`
	Message  string `json:"message"`
}

// Metric is a field a dialect reported that has no typed slot, as a label/value pair; untyped keys are emitted sorted by
// label (a Go map has no order) via sortMetricsByLabel.
type Metric struct {
	Label string `json:"label"`
	Value string `json:"value"`
}

// Cost is a node's own planner cost.
type Cost struct {
	Total   float64  `json:"total"`
	Startup *float64 `json:"startup,omitempty"`
}

// Node is one plan tree node. EstimatedRows is float64, not int: rounding would change stored fixture output. Metrics,
// Issues and Children are non-nil so they marshal as `[]`, never `null`.
type Node struct {
	Label         string   `json:"label"`
	Relation      string   `json:"relation,omitempty"`
	Detail        string   `json:"detail,omitempty"`
	EstimatedRows *float64 `json:"estimatedRows,omitempty"`
	Cost          *Cost    `json:"cost,omitempty"`
	// Metrics are sorted by label; read Raw for the server's exact field order.
	Metrics  []Metric `json:"metrics"`
	Issues   []Issue  `json:"issues"`
	Children []Node   `json:"children"`
}

// NativeCost is the query-level cost a dialect reports, in its own unit.
type NativeCost struct {
	Value float64  `json:"value"`
	Unit  CostUnit `json:"unit"`
}

// Plan is one normalized EXPLAIN result.
type Plan struct {
	Kind              string      `json:"kind"`
	Root              Node        `json:"root"`
	EstimatedRowsRead *float64    `json:"estimatedRowsRead,omitempty"`
	NativeCost        *NativeCost `json:"nativeCost,omitempty"`
	// Issues is the whole-plan roll-up of every node's issues, deduplicated by code (rollupIssues).
	Issues        []Issue `json:"issues"`
	OverThreshold bool    `json:"overThreshold"`
	Raw           string  `json:"raw,omitempty"`
}

// Each parser pushes the issue inline while a scan node is still a local value and threads only bare row counts
// ([]float64) to the plan-level figures: mutating a stored *Node would mutate a stale copy.
