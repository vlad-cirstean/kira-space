package adapters

import (
	"context"
	"regexp"
	"strings"
)

// OpClass is what one console statement would do under the connection's MCP permissions; it layers on
// ReadOnly and each adapter's own enforcement.
type OpClass string

const (
	ClassRead    OpClass = "read"
	ClassWrite   OpClass = "write"
	ClassDDL     OpClass = "ddl"
	ClassUnknown OpClass = "unknown" // classified by nothing; the caller applies its strictest rule
)

// StatementClassifier is optional adapter surface, not an Adapter method: only console kinds can answer,
// and a method every adapter stubs is the hardcoded kind list Caps prevents.
type StatementClassifier interface {
	ClassifyStatement(ctx context.Context, statement string) (OpClass, error)
}

// RemoteClassifier is optional on a StatementClassifier: it reports that classifying can issue
// server round trips (redis fetches its COMMAND table on a cache miss).
type RemoteClassifier interface {
	ClassifiesRemotely() bool
}

var sqlWriteKeywords = map[string]bool{
	"INSERT": true, "UPDATE": true, "DELETE": true, "MERGE": true, "REPLACE": true,
	"UPSERT": true, "COPY": true, "LOAD": true, "IMPORT": true,
}

// TRUNCATE counts as DDL, not write, per the SQL standard.
var sqlDDLKeywords = map[string]bool{
	"CREATE": true, "ALTER": true, "DROP": true, "TRUNCATE": true, "RENAME": true,
	"COMMENT": true, "GRANT": true, "REVOKE": true, "ATTACH": true, "DETACH": true,
	"REINDEX": true, "VACUUM": true, "OPTIMIZE": true, "REFRESH": true, "CLUSTER": true,
	"ANALYZE": true,
}

// DESCRIBE/DESC stay out of the read set: they can wrap ANALYZE, which the EXPLAIN case owns.
var sqlReadKeywords = map[string]bool{
	"SHOW": true, "VALUES": true, "TABLE": true,
}

var sqlAnalyzeKeyword = map[string]bool{"ANALYZE": true, "ANALYSE": true}
var sqlIntoKeyword = map[string]bool{"INTO": true}

func sqlWordBoundaryContainsAny(s string, words map[string]bool) bool {
	for _, field := range strings.FieldsFunc(s, isSQLWordBoundary) {
		if words[strings.ToUpper(field)] {
			return true
		}
	}
	return false
}

func isSQLWordBoundary(r rune) bool {
	return !(r == '_' || (r >= '0' && r <= '9') || (r >= 'a' && r <= 'z') || (r >= 'A' && r <= 'Z'))
}

// ExplainAnalyzeTarget reports whether ANALYZE follows EXPLAIN (executing the target) and the target to
// classify. ok is false only if `(` never balances; callers must not default to ClassRead.
func ExplainAnalyzeTarget(rest string) (hasAnalyze bool, target string, ok bool) {
	if strings.HasPrefix(rest, "(") {
		r := []rune(rest)
		depth := 0
		end := -1
		for i, ch := range r {
			switch ch {
			case '(':
				depth++
			case ')':
				depth--
				if depth == 0 {
					end = i
				}
			}
			if end >= 0 {
				break
			}
		}
		if end < 0 {
			return false, "", false
		}
		options := string(r[1:end])
		target = strings.TrimSpace(string(r[end+1:]))
		return sqlWordBoundaryContainsAny(options, sqlAnalyzeKeyword), target, true
	}
	fields := strings.Fields(rest)
	if len(fields) > 0 && sqlAnalyzeKeyword[strings.ToUpper(fields[0])] {
		return true, strings.TrimSpace(rest[len(fields[0]):]), true
	}
	return false, rest, true
}

// ClassifySQL classifies by leading keyword over comment-stripped text; a dialect parser adds more failure
// surface than it removes and cannot cover ClickHouse.
func ClassifySQL(statement string, d SQLDialect) OpClass {
	stripped := strings.TrimSpace(StripOneTrailingSemicolon(StripSQLComments(statement, d)))

	// Embedded-semicolon guard on the raw statement, not comment-stripped text: a backslash-escaped quote
	// can expose a real `;` inside a `--` comment. One trailing semicolon passes.
	raw := StripOneTrailingSemicolon(strings.TrimSpace(statement))
	if strings.Contains(raw, ";") {
		return ClassUnknown
	}

	fields := strings.Fields(stripped)
	if len(fields) == 0 {
		return ClassUnknown
	}
	keyword := strings.ToUpper(fields[0])

	switch {
	case keyword == "SELECT":
		// SELECT ... INTO creates a table on Postgres and writes a file on MySQL.
		if sqlWordBoundaryContainsAny(stripped, sqlIntoKeyword) {
			return ClassWrite
		}
		return ClassRead
	case keyword == "WITH":
		// Postgres allows a data-modifying CTE, and a DDL statement can follow a CTE, so the whole
		// statement is scanned rather than just the leading keyword.
		if sqlWordBoundaryContainsAny(stripped, sqlDDLKeywords) {
			return ClassDDL
		}
		if sqlWordBoundaryContainsAny(stripped, sqlWriteKeywords) || sqlWordBoundaryContainsAny(stripped, sqlIntoKeyword) {
			return ClassWrite
		}
		return ClassRead
	case keyword == "ANALYZE":
		// MariaDB's ANALYZE [FORMAT=JSON] <stmt> executes <stmt>; Postgres/MySQL ANALYZE <table> is DDL.
		if target, ok := mariadbAnalyzeTarget(strings.TrimSpace(stripped[len(fields[0]):])); ok {
			return ClassifySQL(target, d)
		}
		return ClassDDL
	case sqlReadKeywords[keyword]:
		return ClassRead
	case keyword == "EXPLAIN" || keyword == "DESCRIBE" || keyword == "DESC":
		rest := strings.TrimSpace(stripped[len(fields[0]):])
		hasAnalyze, target, ok := ExplainAnalyzeTarget(rest)
		if !ok {
			// An option list this scanner can't balance may hide ANALYZE: never assume ClassRead.
			return ClassUnknown
		}
		if hasAnalyze {
			// EXPLAIN ANALYZE (bare or Postgres's parenthesised form) runs the statement: classify what follows.
			return ClassifySQL(target, d)
		}
		return ClassRead
	case sqlWriteKeywords[keyword]:
		return ClassWrite
	case sqlDDLKeywords[keyword]:
		return ClassDDL
	default:
		// PRAGMA (journal_mode=WAL writes), SET, transaction verbs (rejected earlier on read-only
		// connections), CALL, DO, EXEC and empty statements land here.
		return ClassUnknown
	}
}

var (
	mariadbAnalyzeFormat = regexp.MustCompile(`(?i)^FORMAT\s*=\s*\w+\s+`)
	mariadbAnalyzeVerbs  = map[string]bool{"SELECT": true, "UPDATE": true, "DELETE": true, "INSERT": true, "REPLACE": true, "WITH": true}
)

// mariadbAnalyzeTarget returns the statement a MariaDB ANALYZE [FORMAT=...] prefix executes, when
// the remainder starts with a DML verb.
func mariadbAnalyzeTarget(rest string) (string, bool) {
	rest = mariadbAnalyzeFormat.ReplaceAllString(rest, "")
	f := strings.Fields(rest)
	return rest, len(f) > 0 && mariadbAnalyzeVerbs[strings.ToUpper(f[0])]
}
