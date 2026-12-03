// Package queryplan is the one EXPLAIN normalizer: pure data transformation importing only
// internal/page, stdlib and i18n.
package queryplan

// CostUnit is the unit a dialect's native cost uses, never compared across dialects.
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

// Metric is a reported field with no typed slot; keys emit sorted by label, as Go maps lack order.
type Metric struct {
	Label string `json:"label"`
	Value string `json:"value"`
}

// Cost is a node's own planner cost.
type Cost struct {
	Total   float64  `json:"total"`
	Startup *float64 `json:"startup,omitempty"`
}

// Node is one plan node; EstimatedRows is float64 (rounding changes fixtures), collections marshal
// as [], never null.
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

// Parsers push issues inline on a local scan node and thread bare row counts: mutating a stored
// *Node would hit a stale copy.
