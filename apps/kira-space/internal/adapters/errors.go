package adapters

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"net"
	"regexp"
	"strconv"
	"strings"
	"syscall"
	"time"
	"unicode"

	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/packages/theme/src/i18n"
)

// ErrorCode is the Go analogue of errors.ts's AdapterErrorCode — a closed set, verbatim from
// errors.ts:4-12. Nothing is ever added here without a matching renderer change:
// apps/kira-space/frontend/src/studio/views/shared/viewOp.ts and state/tabs.ts both branch on these exact
// strings, and a renamed or added code silently stops matching there.
type ErrorCode string

const (
	CodeConnect     = ErrorCode(ipcerr.CodeConnect)
	CodeAuth        = ErrorCode(ipcerr.CodeAuth)
	CodeCancelled   = ErrorCode(ipcerr.CodeCancelled)
	CodeTimeout     = ErrorCode(ipcerr.CodeTimeout)
	CodeNotFound    = ErrorCode(ipcerr.CodeNotFound)
	CodeQuery       = ErrorCode(ipcerr.CodeQuery)
	CodeUnsupported = ErrorCode(ipcerr.CodeUnsupported)
	CodeEngineDown  = ErrorCode(ipcerr.CodeEngineDown)
	CodeInternal    = ErrorCode(ipcerr.CodeInternal)
	CodeContract    = ErrorCode(ipcerr.CodeContract)
	CodeConflict    = ErrorCode(ipcerr.CodeConflict)
)

// ErrReadOnlyRefused marks, via the cause chain, an error where the engine (or Kira's own app-lane
// check) refused a write on a read-only session. Match with IsReadOnlyRefusal, never on message text.
var ErrReadOnlyRefused = errors.New("read-only refusal")

// IsReadOnlyRefusal reports whether err carries ErrReadOnlyRefused.
func IsReadOnlyRefusal(err error) bool { return errors.Is(err, ErrReadOnlyRefused) }

// RefusedWrite wraps cause (may be nil) so IsReadOnlyRefusal matches.
func RefusedWrite(cause error) error {
	if cause == nil {
		return ErrReadOnlyRefused
	}
	return fmt.Errorf("%w: %w", cause, ErrReadOnlyRefused)
}

// Error is the Go analogue of errors.ts's AdapterError (named Error, not AdapterError, per A1 —
// adapters.AdapterError would stutter at every call site).
type Error struct {
	Code    ErrorCode
	Message string
	Cause   error
	// Details is optional JSON the data-plane error frame carries to the renderer: {"changed":true}
	// on a row changed since load, {"outcomeUnknown":true} on a commit whose acknowledgement was lost.
	Details json.RawMessage
}

func (e *Error) Error() string { return e.Message }
func (e *Error) Unwrap() error { return e.Cause }

// New constructs an *Error. cause may be nil.
func New(code ErrorCode, message string, cause error) *Error {
	return &Error{Code: code, Message: message, Cause: cause}
}

// AtStatement returns err carrying the 0-based index of the console statement that failed, as the
// `statementIndex` detail: statements before it ran, so the renderer can tell what a transaction
// the batch opened or closed left behind. Errors that are not an *Error pass through unchanged.
func AtStatement(err error, index int) error {
	return MergeDetails(err, map[string]any{"statementIndex": index})
}

// MergeDetails returns err with fields added to its structured details, keeping what it already
// carried. Errors that are not an *Error pass through unchanged.
func MergeDetails(err error, fields map[string]any) error {
	var ae *Error
	if !errors.As(err, &ae) || ae != err {
		return err
	}
	merged := map[string]any{}
	if len(ae.Details) > 0 {
		_ = json.Unmarshal(ae.Details, &merged)
	}
	for k, v := range fields {
		merged[k] = v
	}
	raw, mErr := json.Marshal(merged)
	if mErr != nil {
		return err
	}
	c := *ae
	c.Details = raw
	return &c
}

// CarryDetails copies from's details onto to when from is an *Error, for a rewrite of one error
// into another that must keep what the first carried.
func CarryDetails(to *Error, from error) *Error {
	var fe *Error
	if errors.As(from, &fe) {
		to.Details = fe.Details
	}
	return to
}

// WithDetails sets the structured details the error frame carries and returns e.
func (e *Error) WithDetails(details string) *Error {
	e.Details = json.RawMessage(details)
	return e
}

// RowChanged is the E_CONFLICT a guarded write answers when the row no longer holds the loaded
// values; details.changed tells the renderer an overwrite confirm is the right answer.
func RowChanged(key string) *Error {
	return T(CodeConflict, "backend.studio.adapter.rowChanged.body", map[string]string{"key": key}, nil).
		WithDetails(`{"changed":true}`)
}

// T builds an Error whose message is catalog text for key. cause may be nil.
func T(code ErrorCode, key string, params map[string]string, cause error) *Error {
	return New(code, i18n.T(key, params), cause)
}

// Internal reports an unexpected fault (a recovered panic). The text is English developer detail;
// the UI shows it behind the generic internal-error wording. cause may be nil.
func Internal(message string, cause error) *Error {
	return New(CodeInternal, message, cause)
}

// Contract reports a Kira bug (an invariant the UI or the adapter itself must uphold). The text is
// English developer text; the UI wraps it in common.error.contract.body. cause may be nil.
func Contract(message string, cause error) *Error {
	return New(CodeContract, message, cause)
}

// ErrStatementTimeout marks a statement stopped by its statement timeout.
var ErrStatementTimeout = errors.New("statement timeout")

// TimeoutDetail is the Cause of a statement-timeout *Error. Elapsed is filled by the host when the
// adapter leaves it zero.
type TimeoutDetail struct {
	Limit, Elapsed time.Duration
	Cause          error
}

func (d *TimeoutDetail) Error() string {
	if d.Cause != nil {
		return ErrStatementTimeout.Error() + ": " + d.Cause.Error()
	}
	return ErrStatementTimeout.Error()
}

func (d *TimeoutDetail) Unwrap() []error {
	if d.Cause == nil {
		return []error{ErrStatementTimeout}
	}
	return []error{ErrStatementTimeout, d.Cause}
}

// StatementTimeout is the E_TIMEOUT error for a statement stopped at limit.
func StatementTimeout(limit, elapsed time.Duration, cause error) *Error {
	return T(CodeTimeout, "backend.studio.adapter.statementTimeout.body",
		map[string]string{"seconds": strconv.FormatFloat(limit.Seconds(), 'f', -1, 64)},
		&TimeoutDetail{Limit: limit, Elapsed: elapsed, Cause: cause})
}

// CodeOf reports the ErrorCode of err via errors.As, for the dispatcher and the router to branch
// on without importing this package's concrete type everywhere.
func CodeOf(err error) (ErrorCode, bool) {
	var ae *Error
	if errors.As(err, &ae) {
		return ae.Code, true
	}
	return "", false
}

// The seven helpers below port errors.ts's own, messages byte-identical (A6).

// Unsupported is errors.ts's unsupported(kind, what) — F18's shared capability-stub message.
func Unsupported(kind, what string) error {
	return T(CodeUnsupported, "backend.studio.adapter.unsupportedFor.body", map[string]string{"what": what, "kind": kind}, nil)
}

// NoQueryConsole is errors.ts's noQueryConsole(kind).
func NoQueryConsole(kind string) error {
	return T(CodeUnsupported, "backend.studio.adapter.noQueryConsole.body", map[string]string{"kind": kind}, nil)
}

// AssertWritable is errors.ts's assertWritable(readOnly) — iter2 F15's shared read-only guard.
func AssertWritable(readOnly bool) error {
	if readOnly {
		return T(CodeUnsupported, "backend.studio.adapter.readOnly.body", nil, RefusedWrite(nil))
	}
	return nil
}

// ReadOnlyViolation is the refusal when a statement escapes a read-only wrap: the connection's own
// read-only mode, or a per-request one (an MCP read on a writable connection).
func ReadOnlyViolation(connReadOnly bool) error {
	if connReadOnly {
		return T(CodeUnsupported, "backend.studio.adapter.readOnly.body", nil, RefusedWrite(nil))
	}
	return T(CodeUnsupported, "backend.studio.adapter.readOnlyRequest.body", nil, RefusedWrite(nil))
}

// OpenTransaction is the refusal of a per-request read-only wrap while the shared connection holds
// a user transaction the wrap would commit or roll back.
func OpenTransaction() error {
	return T(CodeUnsupported, "backend.studio.adapter.openTransaction.body", nil, nil)
}

var (
	sqlReadWrite = regexp.MustCompile(`(?i)READ\s+WRITE`)
	// sqlReadOnlyVarOff catches a statement assigning a falsy value to a read-only-mode session variable
	// the postgres and mysqlfamily adapters rely on (default_transaction_read_only /
	// transaction_read_only on postgres and mysql, tx_read_only on mariadb): the non-standard way to ask
	// for what "READ WRITE" asks. Confirmed against a real Postgres: `SET transaction_read_only = off`
	// inside the wrapping transaction makes it writable, with no "READ WRITE" phrase for sqlReadWrite to
	// catch. A cheap first pass: engines re-verify server state after every statement.
	sqlReadOnlyVarOff = regexp.MustCompile(`(?i)\b(?:default_transaction_read_only|transaction_read_only|tx_read_only)\b"?\s*(?::=|=|TO)\s*['"]?(?:f(?:a(?:l(?:s(?:e)?)?)?)?|n(?:o)?|of(?:f)?|0)\b`)
)

// endsTransaction reports whether stmt (comment-stripped) is a bare COMMIT, END, ABORT or ROLLBACK.
// A read-only console session never needs to end its wrapping transaction mid-batch. Confirmed against
// a real server: `COMMIT; SET SESSION tx_read_only = OFF; ...` (mariadb) or `SET SESSION
// transaction_read_only = OFF` (mysql) ends the wrapper, then the SET applies to the following
// write in autocommit, and neither statement contains "READ WRITE" for sqlReadWrite to catch.
// Postgres is not vulnerable to this sequence, but the rejection is unconditional. ROLLBACK TO
// SAVEPOINT is exempt: it only rewinds.
func endsTransaction(stmt string) bool {
	trimmed := strings.TrimSuffix(strings.TrimSpace(stmt), ";")
	fields := strings.Fields(trimmed)
	if len(fields) == 0 {
		return false
	}
	switch strings.ToUpper(fields[0]) {
	case "COMMIT", "END", "ABORT":
		return true
	case "ROLLBACK":
		for _, f := range fields[1:] {
			if strings.EqualFold(f, "TO") {
				return false
			}
		}
		return true
	default:
		return false
	}
}

// scanQuote returns the exclusive end index of the quoted run opened by r[i] (single quote, double
// quote or backtick). A doubled quote repeats the quote character as content. An unterminated run
// ends at len(r).
//
// Backslash is never an escape here, unlike sqlLex.ts: one scanner serves every dialect without
// knowing which is live, and Postgres standard-conforming strings (default since 9.1) ignore
// backslash. Treating it as an escape would end the span past the real string end and hide a
// statement separator inside it. Exception: escapeBackslash is true for a Postgres E'...' string
// (isEStringOpen, checked by the caller), where backslash always escapes. `E'\' -- '` read as
// ending at the escaped quote once let a smuggled second statement hide behind a false `--`
// comment, bypassing ClassifySQL and AssertNoTransactionEscalation. Other quoted runs where the
// server may treat backslash as an escape (non-standard strings, MySQL/MariaDB, identifiers) are
// caught by the fail-closed backstop AssertNoHiddenStatement (quoteHasBackslash).
func scanQuote(r []rune, i int, escapeBackslash bool) int {
	quote := r[i]
	j := i + 1
	for j < len(r) {
		if escapeBackslash && r[j] == '\\' {
			j += 2
			continue
		}
		if r[j] == quote {
			if j+1 < len(r) && r[j+1] == quote {
				j += 2
				continue
			}
			return j + 1
		}
		j++
	}
	return j
}

// isEStringOpen reports whether the quote at r[i] opens a Postgres E'...'/e'...' string — the one
// case backslash unconditionally escapes regardless of standard_conforming_strings. Requires r[i]
// to be a single quote and the immediately preceding rune to be a standalone E/e: a word boundary
// before it (or start of input), so an identifier merely ending in e/E (`table`, `value`) is never
// mistaken for the prefix.
func isEStringOpen(r []rune, i int) bool {
	if r[i] != '\'' || i == 0 {
		return false
	}
	prev := r[i-1]
	if prev != 'E' && prev != 'e' {
		return false
	}
	if i-2 >= 0 && isSQLIdentRune(r[i-2]) {
		return false
	}
	return true
}

func isSQLIdentRune(r rune) bool {
	return r == '_' || unicode.IsLetter(r) || unicode.IsDigit(r)
}

// scanDollarQuote reports the end index (exclusive) of a Postgres dollar-quoted string opened by
// r[i] == '$' (`$$...$$` or `$tag$...$tag$`, mirroring sql-lex.ts's own regexp), or -1 when r[i]
// doesn't open one — a bare `$` used as an ordinary character (a `$1` placeholder, a
// MySQL identifier) rather than a quote.
func scanDollarQuote(r []rune, i int) int {
	n := len(r)
	j := i + 1
	if j < n && (unicode.IsLetter(r[j]) || r[j] == '_') {
		j++
		for j < n && (unicode.IsLetter(r[j]) || unicode.IsDigit(r[j]) || r[j] == '_') {
			j++
		}
	}
	if j >= n || r[j] != '$' {
		return -1
	}
	tagEnd := j + 1
	tag := r[i:tagEnd]
	for k := tagEnd; k+len(tag) <= n; k++ {
		if runesEqual(r[k:k+len(tag)], tag) {
			return k + len(tag)
		}
	}
	return n
}

func runesEqual(a, b []rune) bool {
	if len(a) != len(b) {
		return false
	}
	for i := range a {
		if a[i] != b[i] {
			return false
		}
	}
	return true
}

// SQLDialect names the comment-lexing differences StripSQLComments must honour. The zero value is
// Postgres's lexer: nesting block comments, `--` always a comment, no `#`.
type SQLDialect struct {
	// HashComments: `#` starts a line comment (MySQL/MariaDB/ClickHouse).
	HashComments bool
	// DashNeedsSpace: `--` is a comment only before whitespace/control or end of input (MySQL).
	DashNeedsSpace bool
	// FlatBlocks: `/* */` does not nest (everything but Postgres).
	FlatBlocks bool
}

var (
	PostgresDialect   = SQLDialect{}
	MySQLDialect      = SQLDialect{HashComments: true, DashNeedsSpace: true, FlatBlocks: true}
	SQLiteDialect     = SQLDialect{FlatBlocks: true}
	ClickHouseDialect = SQLDialect{HashComments: true, DashNeedsSpace: true, FlatBlocks: true}
)

// StripSQLComments replaces every SQL comment (`--` line, `/* */` block) with one space. A comment
// is lexical whitespace: `READ/*x*/WRITE` parses as `READ WRITE`, so deleting it would glue
// keywords together and slip past sqlReadWrite's \s+. Block comments nest on postgres and
// mysql/mariadb (`READ /* /* */ x */ WRITE` parses as `READ WRITE`), so the scan runs by rune with
// a depth counter, not one regexp.
//
// Quote-aware: a quote, backtick or Postgres dollar-quote opened outside a comment is skipped as one
// run, so `--` or `/*` inside a string literal (`SELECT '/*' ; DROP TABLE users`) never starts a
// comment that would swallow the real `;` ClassifySQL's embedded-statement guard needs.
//
// MySQL/MariaDB executable comments: `/*! ... */` and `/*M! ... */`, optionally with a version
// number (`/*!50000 ... */`), run their body as real SQL on those servers. Confirmed against
// MariaDB: `/*!COMMIT*/ /*!SET SESSION tx_read_only = OFF*/ DELETE FROM users` executes all three.
// Stripping the body would hide smuggled COMMIT/SET and `INTO OUTFILE` from the classifier. With no
// dialect argument, the marker is always treated as non-comment, the safe direction: on other
// dialects a real comment starting `/*!` stays visible and can only turn a ClassRead into a false
// ClassUnknown.
//
// Nesting is confirmed only for postgres and mysql/mariadb. SQLite and ClickHouse end a comment at
// the first `*/`, so treating them as nesting can only over-strip, which heads toward ClassUnknown
// or a false read, never a hidden write. The embedded-semicolon guard of AssertNoTransactionEscalation
// and ClassifySQL is the actual backstop: it needs only that a `;` inside a comment or string is
// never mistaken for one outside.
func StripSQLComments(s string, d SQLDialect) string {
	out, _ := lexSQLComments(s, d)
	return out
}

// SQLQuotingHazard reports the first construct in s whose extent a quote-unaware or ANSI-only
// scanner would misjudge: a backslash inside a quoted run (MySQL default, Postgres E'...'), a
// dollar-quoted string, or a MySQL/MariaDB executable comment (`/*! */`, whose body the server
// runs). Lexed under both the Postgres and MySQL dialects, since the caller does not know the
// server; callers refuse the statement, never guess.
func SQLQuotingHazard(s string) (reason string, found bool) {
	for _, d := range []SQLDialect{PostgresDialect, MySQLDialect} {
		if _, reason = lexSQLComments(s, d); reason != "" {
			return reason, true
		}
	}
	return "", false
}

// lexSQLComments is StripSQLComments's scan; hazard names the first quoting hazard met, if any.
func lexSQLComments(s string, d SQLDialect) (stripped, hazard string) {
	r := []rune(s)
	var out strings.Builder
	st := commentScanState{}
	note := func(h string) {
		if hazard == "" {
			hazard = h
		}
	}
	for i := 0; i < len(r); {
		switch {
		case st.depth == 0 && isQuoteStart(r[i]):
			next, chunk := scanQuoteArm(r, i)
			if strings.ContainsRune(chunk, '\\') {
				note("a backslash inside a quoted string")
			}
			out.WriteString(chunk)
			i = next
		case st.depth == 0 && r[i] == '$':
			next, chunk := scanDollarArm(r, i)
			if len(chunk) > 1 {
				note("a dollar-quoted string")
			}
			out.WriteString(chunk)
			i = next
		case st.depth == 0 && startsLineComment(r, i, d):
			next, chunk := scanLineCommentArm(r, i)
			out.WriteString(chunk)
			i = next
		case st.execComment && st.depth == 0 && startsBlockCommentClose(r, i):
			next, chunk := scanExecCommentCloseArm(i)
			out.WriteString(chunk)
			i = next
			st.execComment = false
		case startsBlockCommentOpen(r, i) && !(d.FlatBlocks && st.depth > 0):
			next, chunk, next2 := scanBlockCommentOpenArm(r, i, st)
			if next2.execComment && !st.execComment {
				note("a MySQL/MariaDB executable comment (/*! ... */)")
			}
			out.WriteString(chunk)
			i = next
			st = next2
		case st.depth > 0 && startsBlockCommentClose(r, i):
			next, chunk, newDepth := scanBlockCommentCloseArm(i, st.depth)
			out.WriteString(chunk)
			i = next
			st.depth = newDepth
		case st.depth > 0:
			i++
		default:
			out.WriteRune(r[i])
			i++
		}
	}
	return out.String(), hazard
}

// commentScanState is StripSQLComments's threaded state: block-comment nesting depth and whether
// the scanner is inside a MySQL/MariaDB executable comment (`/*! ... */`).
type commentScanState struct {
	depth       int
	execComment bool
}

func isQuoteStart(c rune) bool { return c == '\'' || c == '"' || c == '`' }

func startsLineComment(r []rune, i int, d SQLDialect) bool {
	if r[i] == '#' {
		return d.HashComments
	}
	if r[i] != '-' || i+1 >= len(r) || r[i+1] != '-' {
		return false
	}
	if !d.DashNeedsSpace || i+2 >= len(r) {
		return true
	}
	c := r[i+2]
	return unicode.IsSpace(c) || unicode.IsControl(c)
}

func startsBlockCommentOpen(r []rune, i int) bool {
	return r[i] == '/' && i+1 < len(r) && r[i+1] == '*'
}

func startsBlockCommentClose(r []rune, i int) bool {
	return r[i] == '*' && i+1 < len(r) && r[i+1] == '/'
}

// scanQuoteArm handles a quoted run opened at r[i] — StripSQLComments's quote-aware pass-through.
func scanQuoteArm(r []rune, i int) (next int, chunk string) {
	end := scanQuote(r, i, isEStringOpen(r, i))
	return end, string(r[i:end])
}

// scanDollarArm handles a `$` at r[i]: a Postgres dollar-quoted string, or an ordinary `$` when it
// doesn't open one.
func scanDollarArm(r []rune, i int) (next int, chunk string) {
	if end := scanDollarQuote(r, i); end >= 0 {
		return end, string(r[i:end])
	}
	return i + 1, string(r[i])
}

// scanLineCommentArm consumes a `--` line comment to end of line, replaced by a single space.
func scanLineCommentArm(r []rune, i int) (next int, chunk string) {
	j := i
	for j < len(r) && r[j] != '\n' {
		j++
	}
	return j, " "
}

// scanExecCommentCloseArm closes an open MySQL/MariaDB executable comment at r[i] ("*/").
func scanExecCommentCloseArm(i int) (next int, chunk string) {
	return i + 2, " "
}

// scanBlockCommentOpenArm handles "/*" at r[i]: either the start of a MySQL/MariaDB executable
// comment (only recognised at depth 0, outside any other exec comment), or an ordinary block
// comment open, which increments nesting depth at any depth.
func scanBlockCommentOpenArm(r []rune, i int, st commentScanState) (next int, chunk string, out commentScanState) {
	if st.depth == 0 && !st.execComment {
		if markerLen := execCommentMarkerLen(r, i); markerLen > 0 {
			return i + markerLen, " ", commentScanState{depth: st.depth, execComment: true}
		}
	}
	return i + 2, "", commentScanState{depth: st.depth + 1, execComment: st.execComment}
}

// scanBlockCommentCloseArm handles "*/" at r[i] while inside a nested block comment (depth > 0).
func scanBlockCommentCloseArm(i int, depth int) (next int, chunk string, newDepth int) {
	newDepth = depth - 1
	if newDepth == 0 {
		return i + 2, " ", newDepth
	}
	return i + 2, "", newDepth
}

// execCommentMarkerLen reports the rune length of a MySQL/MariaDB executable-comment opening
// marker at r[i] — `/*!`, `/*M!`/`/*m!`, each optionally followed by a run of digits (the
// version-gate number) — or 0 when r[i:] does not open one. Digits are consumed as part of the
// marker (not SQL body): they gate which server version runs the body, they are never themselves
// part of the statement.
func execCommentMarkerLen(r []rune, i int) int {
	n := len(r)
	j := i + 2 // past "/*"
	switch {
	case j < n && r[j] == '!':
		j++
	case j+1 < n && (r[j] == 'M' || r[j] == 'm') && r[j+1] == '!':
		j += 2
	default:
		return 0
	}
	for j < n && r[j] >= '0' && r[j] <= '9' {
		j++
	}
	return j - i
}

// AssertNoTransactionEscalation is a console-Execute backstop for postgres/mysqlfamily. Both enforce
// read-only with a session default (default_transaction_read_only / SESSION TRANSACTION READ ONLY)
// set at connect and an explicit read-only transaction around each Execute() batch; a statement
// inside that transaction may try to escape. Three angles are rejected, each confirmed against a
// real server (see StripSQLComments, sqlReadOnlyVarOff, endsTransaction): the standard `READ WRITE`
// phrase, assigning a falsy value to a read-only variable, and a bare COMMIT/END/ROLLBACK ending the
// wrapper. Not complete against every possible escalation: a backstop over the real enforcement,
// not a substitute.
func AssertNoTransactionEscalation(statements []string, d SQLDialect) error {
	for _, stmt := range statements {
		if err := AssertNoHiddenStatement(stmt, d); err != nil {
			return err
		}
		stripped := StripSQLComments(stmt, d)
		if sqlReadWrite.MatchString(stripped) || sqlReadOnlyVarOff.MatchString(stripped) || endsTransaction(stripped) {
			return T(CodeUnsupported, "backend.studio.adapter.readOnly.body", nil, nil)
		}
	}
	return nil
}

// AssertNoHiddenStatement is the fail-closed backstop for a read-only Postgres connection over raw
// SQL treated as one unit without full parsing: a console statement (via
// AssertNoTransactionEscalation) or a grid filter or text-sort clause concatenated into a
// WHERE/ORDER BY and run over pgx's simple protocol, which executes every statement in the string.
// It rejects:
//
//   - quoteHasBackslash: a quoted run containing a backslash. scanQuote special-cases only E'...'
//     strings; an ordinary string honours backslash when standard_conforming_strings is off at
//     runtime, which parse time cannot detect, so the quote end cannot be trusted.
//   - a `;` surviving in the comment-stripped text after one legitimate trailing semicolon is
//     removed: a hidden second statement.
func AssertNoHiddenStatement(s string, d SQLDialect) error {
	if quoteHasBackslash(s) {
		return T(CodeUnsupported, "backend.studio.adapter.readOnly.body", nil, nil)
	}
	stripped := strings.TrimSpace(StripOneTrailingSemicolon(strings.TrimSpace(StripSQLComments(s, d))))
	if strings.Contains(stripped, ";") {
		return T(CodeUnsupported, "backend.studio.adapter.readOnly.body", nil, nil)
	}
	return nil
}

// quoteHasBackslash reports whether any quoted run in s (as scanQuote's own doubled-quote
// convention delimits it, backslash never treated as an escape here — the ordinary, conservative
// reading) contains a raw backslash. A Postgres dollar-quoted run is skipped over (never itself
// ambiguous — its terminator is its own repeated `$tag$`, not a quote character a backslash could
// interact with) so it is never mistaken for one.
func quoteHasBackslash(s string) bool {
	r := []rune(s)
	for i := 0; i < len(r); {
		switch {
		case isQuoteStart(r[i]):
			end := scanQuote(r, i, false)
			if strings.ContainsRune(string(r[i:end]), '\\') {
				return true
			}
			i = end
		case r[i] == '$':
			if end := scanDollarQuote(r, i); end >= 0 {
				i = end
				continue
			}
			i++
		default:
			i++
		}
	}
	return false
}

// CheckNotStarted is errors.ts's assertNotCancelled(ctx) — Adapter rule 2's pre-flight check,
// reporting a cancel that landed before the call started.
func CheckNotStarted(ctx context.Context) error {
	if ctx.Err() != nil {
		return T(CodeCancelled, "backend.studio.adapter.cancelledBeforeStart.body", nil, ctx.Err())
	}
	return nil
}

// CheckCancelled is errors.ts's throwIfCancelled(ctx) — the mid-flight sibling, re-run after an
// await, not before starting.
func CheckCancelled(ctx context.Context) error {
	if ctx.Err() != nil {
		return T(CodeCancelled, "backend.studio.adapter.cancelled.body", nil, ctx.Err())
	}
	return nil
}

// RequireConnected is errors.ts's requireConnected(handle) — the "did connect() ever run" guard.
func RequireConnected[H any](handle *H) (*H, error) {
	if handle == nil {
		return nil, T(CodeConnect, "backend.studio.adapter.notConnected.body", nil, nil)
	}
	return handle, nil
}

// NetError is ClassifyNetError's result — the independent facts six adapters' own mapError
// functions each re-derived inline. A shared detection pass, not a shared decision:
// the six route these facts to different ErrorCodes in different priority order (mysqlfamily and
// postgres treat a timeout as CodeConnect; clickhouse treats it as CodeTimeout; redis matches any
// net.Error unconditionally; kafka and awscfg match *net.OpError with no timeout distinction at
// all), so ClassifyNetError reports facts only and leaves that dispatch to each caller.
type NetError struct {
	DNS        bool
	Refused    bool
	OpError    *net.OpError
	NetTimeout bool
	IsNetError bool
}

// ClassifyNetError runs the errors.As/errors.Is checks every adapter's mapError repeated inline.
func ClassifyNetError(err error) NetError {
	var ne NetError
	var dnsErr *net.DNSError
	ne.DNS = errors.As(err, &dnsErr)
	ne.Refused = errors.Is(err, syscall.ECONNREFUSED)
	var opErr *net.OpError
	if errors.As(err, &opErr) {
		ne.OpError = opErr
	}
	var netErr net.Error
	if errors.As(err, &netErr) {
		ne.IsNetError = true
		ne.NetTimeout = netErr.Timeout()
	}
	return ne
}
