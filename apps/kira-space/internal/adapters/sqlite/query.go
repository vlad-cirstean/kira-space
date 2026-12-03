package sqlite

import (
	"context"
	"database/sql"
	"regexp"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
)

// Patterns for what may follow the first top-level ';': whitespace, one ';', SQL comments.
var (
	commentLine           = regexp.MustCompile(`--[^\n]*`)
	commentBlock          = regexp.MustCompile(`(?s)/\*.*?\*/`)
	whitespaceOrSemicolon = regexp.MustCompile(`[\s;]`)
)

// createTrigger matches a statement that opens with CREATE [TEMP] TRIGGER, after any comments.
var createTrigger = regexp.MustCompile(`(?is)^(?:\s|--[^\n]*\n|/\*.*?\*/)*create\s+(?:temp\s+|temporary\s+)?trigger\b`)

// wordAt returns the lowercase keyword at i, or "" mid-identifier or on a non-letter.
func wordAt(s string, i int) string {
	if i > 0 && isWordByte(s[i-1]) || !isWordByte(s[i]) {
		return ""
	}
	j := i
	for j < len(s) && isWordByte(s[j]) {
		j++
	}
	return strings.ToLower(s[i:j])
}

func isWordByte(c byte) bool {
	return c == '_' || c >= '0' && c <= '9' || c >= 'a' && c <= 'z' || c >= 'A' && c <= 'Z'
}

// triggerDepth counts BEGIN and CASE blocks in a trigger body; each END closes one.
func triggerDepth(depth int, word string) int {
	switch word {
	case "begin", "case":
		return depth + 1
	case "end":
		return max(depth-1, 0)
	}
	return depth
}

const (
	scanNormal = iota
	scanLineComment
	scanBlockComment
	scanSingle
	scanDouble
	scanBacktick
)

// scanNormalArm handles the top-level state: comment/quote openers switch state, ';' is the match.
func scanNormalArm(s string, i int) (nextIndex, nextState int, found bool) {
	c := s[i]
	switch {
	case c == '-' && i+1 < len(s) && s[i+1] == '-':
		return i + 1, scanLineComment, false
	case c == '/' && i+1 < len(s) && s[i+1] == '*':
		return i + 1, scanBlockComment, false
	case c == '\'':
		return i, scanSingle, false
	case c == '"':
		return i, scanDouble, false
	case c == '`':
		return i, scanBacktick, false
	case c == ';':
		return i, scanNormal, true
	}
	return i, scanNormal, false
}

func scanLineCommentArm(s string, i int) (nextIndex, nextState int) {
	if s[i] == '\n' {
		return i, scanNormal
	}
	return i, scanLineComment
}

func scanBlockCommentArm(s string, i int) (nextIndex, nextState int) {
	if s[i] == '*' && i+1 < len(s) && s[i+1] == '/' {
		return i + 1, scanNormal
	}
	return i, scanBlockComment
}

// scanQuoteArm: a doubled quote char is escaped, a lone one closes the literal.
func scanQuoteArm(s string, i int, quote byte, state int) (nextIndex, nextState int) {
	if s[i] == quote {
		if i+1 < len(s) && s[i+1] == quote {
			return i + 1, state
		}
		return i, scanNormal
	}
	return i, state
}

func scanSingleArm(s string, i int) (nextIndex, nextState int) {
	return scanQuoteArm(s, i, '\'', scanSingle)
}

func scanDoubleArm(s string, i int) (nextIndex, nextState int) {
	return scanQuoteArm(s, i, '"', scanDouble)
}

func scanBacktickArm(s string, i int) (nextIndex, nextState int) {
	return scanQuoteArm(s, i, '`', scanBacktick)
}

// firstTopLevelSemicolon returns the first ';' outside comments and literals, or -1; database/sql
// gives no signal.
func firstTopLevelSemicolon(s string) int {
	state := scanNormal
	trigger := createTrigger.MatchString(s)
	depth := 0
	for i := 0; i < len(s); i++ {
		var next, nextState int
		var found bool
		switch state {
		case scanNormal:
			if trigger {
				if w := wordAt(s, i); w != "" {
					depth = triggerDepth(depth, w)
					i += len(w) - 1
					continue
				}
			}
			next, nextState, found = scanNormalArm(s, i)
			// A trigger body holds its own ';'; only the one after END ends it.
			found = found && depth == 0
		case scanLineComment:
			next, nextState = scanLineCommentArm(s, i)
		case scanBlockComment:
			next, nextState = scanBlockCommentArm(s, i)
		case scanSingle:
			next, nextState = scanSingleArm(s, i)
		case scanDouble:
			next, nextState = scanDoubleArm(s, i)
		case scanBacktick:
			next, nextState = scanBacktickArm(s, i)
		}
		if found {
			return next
		}
		i = next
		state = nextState
	}
	return -1
}

// assertSingleStatement must precede the driver, which runs a multi-statement string in full.
func assertSingleStatement(sqlText string) error {
	idx := firstTopLevelSemicolon(sqlText)
	if idx < 0 {
		return nil
	}
	remainder := commentLine.ReplaceAllString(sqlText[idx+1:], "")
	remainder = commentBlock.ReplaceAllString(remainder, "")
	remainder = whitespaceOrSemicolon.ReplaceAllString(remainder, "")
	if remainder != "" {
		return adapters.T(adapters.CodeQuery, "backend.studio.adapter.multipleStatements.body", nil, nil)
	}
	return nil
}

var setCommand = adapters.SetCommand

// runRows runs a query with a per-row callback; ctx is the adapter's driverCtx.
func runRows(ctx context.Context, conn *sql.Conn, sqlText string, params []any, op *adapters.OpCtx, logParams bool, scan func(*sql.Rows) error) error {
	setCommand(op, sqlText, params, logParams)
	if err := assertSingleStatement(sqlText); err != nil {
		return err
	}
	if err := adapters.CheckNotStarted(ctx); err != nil {
		return err
	}

	rows, err := conn.QueryContext(ctx, sqlText, params...)
	if err != nil {
		return mapError(err)
	}
	defer rows.Close()
	for rows.Next() {
		if err := scan(rows); err != nil {
			return mapError(err)
		}
	}
	if err := rows.Err(); err != nil {
		return mapError(err)
	}
	return nil
}

// runArrayQuery scans rows into []any with native values; int64 is exact.
func runArrayQuery(ctx context.Context, conn *sql.Conn, sqlText string, params []any, op *adapters.OpCtx, logParams bool) ([][]any, error) {
	var out [][]any
	// rows.Columns() allocates per call and the count is fixed: call it once.
	var numCols int
	var gotCols bool
	err := runRows(ctx, conn, sqlText, params, op, logParams, func(rows *sql.Rows) error {
		if !gotCols {
			cols, err := rows.Columns()
			if err != nil {
				return err
			}
			numCols = len(cols)
			gotCols = true
		}
		vals := make([]any, numCols)
		dest := make([]any, numCols)
		for i := range vals {
			dest[i] = &vals[i]
		}
		if err := rows.Scan(dest...); err != nil {
			return err
		}
		out = append(out, vals)
		return nil
	})
	return out, err
}

// streamArrayQuery is single-pass: onRow gets each row once, no [][]any to transpose.
func streamArrayQuery(ctx context.Context, conn *sql.Conn, sqlText string, params []any, op *adapters.OpCtx, logParams bool, onRow func(row []any) error) error {
	// See runArrayQuery's identical comment above: the column count never changes mid-query.
	var numCols int
	var gotCols bool
	return runRows(ctx, conn, sqlText, params, op, logParams, func(rows *sql.Rows) error {
		if !gotCols {
			cols, err := rows.Columns()
			if err != nil {
				return err
			}
			numCols = len(cols)
			gotCols = true
		}
		vals := make([]any, numCols)
		dest := make([]any, numCols)
		for i := range vals {
			dest[i] = &vals[i]
		}
		if err := rows.Scan(dest...); err != nil {
			return err
		}
		return onRow(vals)
	})
}

// runCommand runs INSERT, UPDATE or DELETE; suppressCommand means setCommand already ran for the
// batch.
func runCommand(ctx context.Context, conn *sql.Conn, sqlText string, params []any, op *adapters.OpCtx, suppressCommand bool) (int64, error) {
	if !suppressCommand {
		op.SetCommand(sqlText)
	}
	if err := assertSingleStatement(sqlText); err != nil {
		return 0, err
	}
	if err := adapters.CheckNotStarted(ctx); err != nil {
		return 0, err
	}

	result, err := conn.ExecContext(ctx, sqlText, params...)
	if err != nil {
		return 0, mapError(err)
	}
	n, err := result.RowsAffected()
	if err != nil {
		return 0, mapError(err)
	}
	return n, nil
}
