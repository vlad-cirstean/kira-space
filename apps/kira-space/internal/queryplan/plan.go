// Package queryplan is the app's one EXPLAIN normalizer: the console (ConsoleService.Explain),
// dbmcp's explain_query and the expensive-query gate all compose, run and parse through it. Every
// function is pure data transformation over the page each dialect's EXPLAIN returns, so the
// package imports internal/page, stdlib and i18n only — never internal/dbmcp, never
// internal/adapters.
//
// testdata/*.{input,expected}.json pins the parsers: parse_test.go reads each pair.
package queryplan

// CostUnit is the unit a dialect's own native cost figure is reported in — never compared across
// dialects (MariaDB's and MySQL's identically-named `cost` field
// disagree by three orders of magnitude for a comparable scan). "none" covers SQLite and
// ClickHouse, which report no cost.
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

// Metric is every field a dialect reported that this model has no typed slot for, projected as a
// label/value pair. Go decodes each node twice (once into a typed struct, once into a map); a Go
// map has no insertion order, so the untyped keys are emitted sorted by label through parse.go's
// own shared helper. That order is deliberately non-contractual — see this field's own note below.
type Metric struct {
	Label string `json:"label"`
	Value string `json:"value"`
}

// Cost is a node's own planner cost.
type Cost struct {
	Total   float64  `json:"total"`
	Startup *float64 `json:"startup,omitempty"`
}

// Node is one plan tree node. EstimatedRows is float64, not int: Postgres's "Plan Rows" and
// MariaDB's "rows" are JSON numbers, and rounding them would change stored fixture output.
// Metrics, Issues and Children are always non-nil slices so they marshal as `[]`, never `null`.
type Node struct {
	Label         string   `json:"label"`
	Relation      string   `json:"relation,omitempty"`
	Detail        string   `json:"detail,omitempty"`
	EstimatedRows *float64 `json:"estimatedRows,omitempty"`
	Cost          *Cost    `json:"cost,omitempty"`
	// Metrics' own order is not contractual (§2.3) — sorted by label, not the server's own
	// response order. A client that needs the server's exact field order reads Raw instead, which
	// is verbatim.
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
	// Issues is the whole-plan roll-up of every node's own issues, deduplicated by code — see
	// issues.go's rollupIssues.
	Issues        []Issue `json:"issues"`
	OverThreshold bool    `json:"overThreshold"`
	Raw           string  `json:"raw,omitempty"`
}

// Each Go parser pushes that issue inline while a scan node is still the function's
// own local value, before it is copied into its parent's Children slice, and only threads the
// bare row counts ([]float64) through to compute the plan-level estimatedRowsRead/overThreshold
// (issues.go's maxEstimatedRows/isOverThreshold) — mutating through a stored *Node here would be
// mutating a copy already left behind once that Node's value is appended into its parent.
