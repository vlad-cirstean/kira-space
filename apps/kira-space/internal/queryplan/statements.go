package queryplan

import (
	"regexp"
	"strings"
)

// leadingCommentRE strips leading line and block comments before the leading keyword check.
var leadingCommentRE = regexp.MustCompile(`(?s)^\s*(?:--[^\n]*\n|/\*.*?\*/\s*)*`)

var explainableRE = regexp.MustCompile(`(?i)^(SELECT|WITH)\b`)
var trailingSemicolonRE = regexp.MustCompile(`;\s*$`)

// Explainable requires a leading SELECT/WITH and no embedded `;` (as ClassifySQL): Postgres runs a
// smuggled second statement past the EXPLAIN wrapper.
func Explainable(sql string) bool {
	stripped := strings.TrimLeft(leadingCommentRE.ReplaceAllString(sql, ""), " \t\r\n")
	if !explainableRE.MatchString(stripped) {
		return false
	}
	raw := trailingSemicolonRE.ReplaceAllString(sql, "")
	return !strings.Contains(raw, ";")
}

// StatementsFor composes the EXPLAIN statements for kind, never ANALYZE.
func StatementsFor(kind, sql string) []string {
	switch kind {
	case "postgres":
		return []string{"EXPLAIN (FORMAT JSON, COSTS TRUE, VERBOSE FALSE, SETTINGS FALSE, BUFFERS FALSE) " + sql}
	case "mysql", "mariadb":
		return []string{"EXPLAIN FORMAT=JSON " + sql}
	case "sqlite":
		return []string{"EXPLAIN QUERY PLAN " + sql}
	case "clickhouse":
		return []string{
			"EXPLAIN PLAN json = 1, indexes = 1, description = 1 " + sql,
			"EXPLAIN ESTIMATE " + sql,
		}
	default:
		return []string{}
	}
}

// Supported reports whether kind has an EXPLAIN this package composes and parses.
func Supported(kind string) bool {
	return len(StatementsFor(kind, "x")) > 0
}

// HasRowEstimate reports whether kind's plan has an estimated row count: Supported minus sqlite;
// mirrors connection.ts ROW_ESTIMATE_KINDS.
func HasRowEstimate(kind string) bool {
	return Supported(kind) && kind != "sqlite"
}
