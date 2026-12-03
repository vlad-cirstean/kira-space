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

// ErrorCode is the closed set viewOp.ts branches on; add one only with a renderer change.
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

// ErrReadOnlyRefused marks, via the cause chain, a refused write on a read-only session; match with
// IsReadOnlyRefusal.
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

// Error is the adapter error, named to avoid the adapters.AdapterError stutter.
type Error struct {
	Code    ErrorCode
	Message string
	Cause   error
	// Details is optional JSON for the error frame: {"changed":true}, {"outcomeUnknown":true}.
	Details json.RawMessage
}

func (e *Error) Error() string { return e.Message }
func (e *Error) Unwrap() error { return e.Cause }

// New constructs an *Error. cause may be nil.
func New(code ErrorCode, message string, cause error) *Error {
	return &Error{Code: code, Message: message, Cause: cause}
}

// AtStatement tags err with the 0-based failed console statement index; non-*Error passes through.
func AtStatement(err error, index int) error {
	return MergeDetails(err, map[string]any{"statementIndex": index})
}

// MergeDetails adds fields to err's structured details, keeping existing ones; non-*Error passes
// through.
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

// CarryDetails copies from's details onto to, for rewriting one error into another.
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

// RowChanged is the E_CONFLICT for a guarded write whose row changed; details.changed asks for an
// overwrite confirm.
func RowChanged(key string) *Error {
	return T(CodeConflict, "backend.studio.adapter.rowChanged.body", map[string]string{"key": key}, nil).
		WithDetails(`{"changed":true}`)
}

// T builds an Error whose message is catalog text for key. cause may be nil.
func T(code ErrorCode, key string, params map[string]string, cause error) *Error {
	return New(code, i18n.T(key, params), cause)
}

// Internal reports an unexpected fault such as a recovered panic; text is developer English, cause
// may be nil.
func Internal(message string, cause error) *Error {
	return New(CodeInternal, message, cause)
}

// Contract reports a Kira bug (a violated invariant); text is developer English, cause may be nil.
func Contract(message string, cause error) *Error {
	return New(CodeContract, message, cause)
}

// ErrStatementTimeout marks a statement stopped by its statement timeout.
var ErrStatementTimeout = errors.New("statement timeout")

// TimeoutDetail is the Cause of a statement-timeout *Error; the host fills Elapsed when zero.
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

// CodeOf reports err's ErrorCode via errors.As, so callers branch without the concrete type.
func CodeOf(err error) (ErrorCode, bool) {
	var ae *Error
	if errors.As(err, &ae) {
		return ae.Code, true
	}
	return "", false
}

// Unsupported is the shared capability-stub message.
func Unsupported(kind, what string) error {
	return T(CodeUnsupported, "backend.studio.adapter.unsupportedFor.body", map[string]string{"what": what, "kind": kind}, nil)
}

// NoQueryConsole is the refusal for a kind without a query console.
func NoQueryConsole(kind string) error {
	return T(CodeUnsupported, "backend.studio.adapter.noQueryConsole.body", map[string]string{"kind": kind}, nil)
}

// AssertWritable returns the shared read-only refusal when readOnly is set.
func AssertWritable(readOnly bool) error {
	if readOnly {
		return T(CodeUnsupported, "backend.studio.adapter.readOnly.body", nil, RefusedWrite(nil))
	}
	return nil
}

// ReadOnlyViolation is the refusal when a statement escapes a read-only wrap, connection or
// per-request.
func ReadOnlyViolation(connReadOnly bool) error {
	if connReadOnly {
		return T(CodeUnsupported, "backend.studio.adapter.readOnly.body", nil, RefusedWrite(nil))
	}
	return T(CodeUnsupported, "backend.studio.adapter.readOnlyRequest.body", nil, RefusedWrite(nil))
}

// OpenTransaction refuses a per-request read-only wrap while the connection holds a user
// transaction.
func OpenTransaction() error {
	return T(CodeUnsupported, "backend.studio.adapter.openTransaction.body", nil, nil)
}

var (
	sqlReadWrite = regexp.MustCompile(`(?i)READ\s+WRITE`)
	// sqlReadOnlyVarOff catches a falsy read-only session variable, e.g. `SET transaction_read_only
	// = off`; engines re-verify.
	sqlReadOnlyVarOff = regexp.MustCompile(`(?i)\b(?:default_transaction_read_only|transaction_read_only|tx_read_only)\b"?\s*(?::=|=|TO)\s*['"]?(?:f(?:a(?:l(?:s(?:e)?)?)?)?|n(?:o)?|of(?:f)?|0)\b`)
)

// endsTransaction reports a bare COMMIT, END, ABORT or ROLLBACK, which ends the read-only wrapper;
// ROLLBACK TO SAVEPOINT is exempt.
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

// scanQuote returns the quoted run's exclusive end; a doubled quote is content. Backslash escapes
// only in Postgres E'...': the scanner is dialect-blind and standard-conforming strings ignore
// backslash. Treating it as an escape elsewhere lets `E'\' -- '` hide a real `;` and a second
// statement from ClassifySQL and AssertNoTransactionEscalation. quoteHasBackslash fails closed.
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

// isEStringOpen reports whether the quote at r[i] opens E'...', needing a standalone E/e.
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

// scanDollarQuote returns the end of a Postgres dollar-quoted string at r[i], or -1 for an ordinary
// `$`.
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

// SQLDialect names comment-lexing differences; the zero value is Postgres: nesting blocks, `--`
// always a comment.
type SQLDialect struct {
	// HashComments: `#` starts a line comment (MySQL/MariaDB/ClickHouse).
	HashComments bool
	// DashNeedsSpace: `--` is a comment only before whitespace or end (MySQL).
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

// StripSQLComments blanks comments, quote-aware; executable comments (`/*!`, `/*!50000`) stay.
func StripSQLComments(s string, d SQLDialect) string {
	// `/*!COMMIT*/ /*!SET x*/ DELETE` runs all three, so stripping would hide them.
	out, _ := lexSQLComments(s, d)
	return out
}

// SQLQuotingHazard reports the first construct a quote-unaware scanner misjudges (`/*!`,
// `/*!50000`) under both dialects.
func SQLQuotingHazard(s string) (reason string, found bool) {
	for _, d := range []SQLDialect{PostgresDialect, MySQLDialect} {
		if _, reason = lexSQLComments(s, d); reason != "" {
			return reason, true
		}
	}
	return "", false
}

// lexSQLComments is StripSQLComments's scan; hazard names the first quoting hazard.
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

// commentScanState holds block-comment depth and whether inside a MySQL executable
// comment (`/*! */`).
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

func scanQuoteArm(r []rune, i int) (next int, chunk string) {
	end := scanQuote(r, i, isEStringOpen(r, i))
	return end, string(r[i:end])
}

func scanDollarArm(r []rune, i int) (next int, chunk string) {
	if end := scanDollarQuote(r, i); end >= 0 {
		return end, string(r[i:end])
	}
	return i + 1, string(r[i])
}

func scanLineCommentArm(r []rune, i int) (next int, chunk string) {
	j := i
	for j < len(r) && r[j] != '\n' {
		j++
	}
	return j, " "
}

func scanExecCommentCloseArm(i int) (next int, chunk string) {
	return i + 2, " "
}

func scanBlockCommentOpenArm(r []rune, i int, st commentScanState) (next int, chunk string, out commentScanState) {
	if st.depth == 0 && !st.execComment {
		if markerLen := execCommentMarkerLen(r, i); markerLen > 0 {
			return i + markerLen, " ", commentScanState{depth: st.depth, execComment: true}
		}
	}
	return i + 2, "", commentScanState{depth: st.depth + 1, execComment: st.execComment}
}

func scanBlockCommentCloseArm(i int, depth int) (next int, chunk string, newDepth int) {
	newDepth = depth - 1
	if newDepth == 0 {
		return i + 2, " ", newDepth
	}
	return i + 2, "", newDepth
}

// execCommentMarkerLen returns the executable-comment opener length at r[i] (/*!, /*M!, digits), or
// 0.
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

// AssertNoTransactionEscalation rejects `READ WRITE`, falsy read-only assignments and bare
// COMMIT/END/ROLLBACK in console Execute.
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

// AssertNoHiddenStatement rejects quoted backslashes and extra `;` in raw Postgres SQL, which pgx
// runs as every statement.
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

// quoteHasBackslash reports a raw backslash in any quoted run, skipping dollar quotes.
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

// CheckNotStarted reports a cancel that landed before the call started.
func CheckNotStarted(ctx context.Context) error {
	if ctx.Err() != nil {
		return T(CodeCancelled, "backend.studio.adapter.cancelledBeforeStart.body", nil, ctx.Err())
	}
	return nil
}

// CheckCancelled is the mid-flight sibling of CheckNotStarted, re-run after a blocking call.
func CheckCancelled(ctx context.Context) error {
	if ctx.Err() != nil {
		return T(CodeCancelled, "backend.studio.adapter.cancelled.body", nil, ctx.Err())
	}
	return nil
}

// RequireConnected guards against use before connect() ran.
func RequireConnected[H any](handle *H) (*H, error) {
	if handle == nil {
		return nil, T(CodeConnect, "backend.studio.adapter.notConnected.body", nil, nil)
	}
	return handle, nil
}

// NetError holds the network-failure facts adapters re-derived; each mapError routes them to its
// own codes.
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
