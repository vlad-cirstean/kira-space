package queryplan

import (
	"regexp"
	"strings"
)

// leadingCommentRE strips leading line and block comments before the leading keyword check.
var leadingCommentRE = regexp.MustCompile(`(?s)^\s*(?:--[^\n]*\n|/\*.*?\*/\s*)*`)

var explainableRE = regexp.MustCompile(`(?i)^(SELECT|WITH)\b`)
var trailingSemicolonRE = regexp.MustCompile(`;\s*$`)

// Explainable strips leading comments, then requires a leading SELECT/WITH. A second statement smuggled behind it is the
// risk: the splitter can be fooled and Postgres's simple protocol runs every command in one Query message, past the EXPLAIN
// wrapper. So, as adapters.ClassifySQL does, the embedded-`;` check runs on the raw text after stripping at most one
// trailing `;`. A `;` inside a string literal costs a disabled Explain action, never a write.
func Explainable(sql string) bool {
	stripped := strings.TrimLeft(leadingCommentRE.ReplaceAllString(sql, ""), " \t\r\n")
	if !explainableRE.MatchString(stripped) {
		return false
	}
	raw := trailingSemicolonRE.ReplaceAllString(sql, "")
	return !strings.Contains(raw, ";")
}

// StatementsFor composes the EXPLAIN statements for kind. Never composes ANALYZE on any dialect.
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

// Supported reports whether kind has an EXPLAIN this package can compose and parse: exactly len(StatementsFor(kind, "x")) > 0.
func Supported(kind string) bool {
	return len(StatementsFor(kind, "x")) > 0
}

// HasRowEstimate reports whether kind's plan carries an estimated rows read: Supported minus sqlite, whose
// EXPLAIN QUERY PLAN has none. Mirrored by connection.ts ROW_ESTIMATE_KINDS.
func HasRowEstimate(kind string) bool {
	return Supported(kind) && kind != "sqlite"
}
