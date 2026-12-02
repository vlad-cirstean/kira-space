package gitclient

import (
	"context"
	"errors"
	"strconv"
	"strings"
)

// ErrorKind is gitclient's own closed error vocabulary — exit code + stderr classified into a
// small set a caller can branch on, mirroring httpclient.ErrorCode's own reasoning (follows
// bridge/http.go's precedent, and httpclient/errors.go is the direct model). This set grows
// as real porcelain operations arrive (a merge conflict, a rejected push); it only ever
// produces the kinds its own two commands (`--version`, `rev-parse`) can hit.
type ErrorKind string

const (
	// KindNotARepository — rev-parse run outside any git repository ("not a git repository (or
	// any of the parent directories)").
	KindNotARepository ErrorKind = "notARepository"
	// KindPermissionDenied — the git binary or a path it touched refused access.
	KindPermissionDenied ErrorKind = "permissionDenied"
	// KindCancelled — ctx.Err() == context.Canceled: the caller gave up, not a failure.
	KindCancelled ErrorKind = "cancelled"
	// KindTimeout — context.DeadlineExceeded.
	KindTimeout ErrorKind = "timeout"
	// KindUnknown — every other nonzero exit or spawn failure; Message still carries stderr (or
	// the spawn error) verbatim for a log line, even when this package has no better label for it.
	KindUnknown ErrorKind = "unknown"
)

// ErrDirMissing is Start's refusal to spawn in a working directory that no longer exists (a repo
// deleted while open); Classify maps it to KindNotARepository.
var ErrDirMissing = errors.New("working directory no longer exists")

// Error is gitclient's own error type. Command/ExitCode/Stderr are the raw material Classify
// worked from, kept on the value for a caller that wants to log more than the classified Kind.
type Error struct {
	Kind     ErrorKind
	Command  []string
	ExitCode int
	Stderr   string
	Cause    error
}

// Error returns a one-line summary — the argv, the classified kind, and the first non-empty line
// of stderr (or the exit code, when stderr is empty) — never the whole of stderr, which stays on
// the struct for a caller that wants it in full ("raw stderr never crosses" the wire, matching
// upstream's own errors.ts contract).
func (e *Error) Error() string {
	return "git " + strings.Join(e.Command, " ") + " failed (" + string(e.Kind) + "): " + e.summary()
}

func (e *Error) summary() string {
	for _, line := range strings.Split(e.Stderr, "\n") {
		if trimmed := strings.TrimSpace(line); trimmed != "" {
			return trimmed
		}
	}
	if e.Cause != nil {
		return e.Cause.Error()
	}
	return "exited " + strconv.Itoa(e.ExitCode)
}

func (e *Error) Unwrap() error { return e.Cause }

// KindOf reports err's ErrorKind via errors.As, for a caller to branch on without importing this
// package's concrete type — mirrors httpclient.CodeOf.
func KindOf(err error) (ErrorKind, bool) {
	var e *Error
	if errors.As(err, &e) {
		return e.Kind, true
	}
	return "", false
}

// notARepoNeedles are the stderr substrings every git subcommand this package spawns uses for
// "not inside a repository" — stable across the versions this app's 2.38 floor covers, and
// deliberately not full-sentence-matched (git's own wording has punctuation/parenthetical
// variance across platforms) the same way httpclient never full-string-matches an OS error.
var notARepoNeedles = []string{
	"not a git repository",
}

var permissionNeedles = []string{
	"permission denied",
	"operation not permitted",
}

// Classify turns a spawn outcome into gitclient's own Error. ctx is checked first (F20/ own point
// in httpclient/client.go: a caller cancelling mid-run must classify as KindCancelled, not whatever
// exit code the killed process happened to leave behind).
func Classify(ctx context.Context, command []string, res Result, runErr error) error {
	if ctxErr := ctx.Err(); ctxErr != nil {
		// A process that exited 0 just before the cancel landed leaves runErr nil; the cause must
		// still unwrap to the context error so callers' errors.Is(err, context.Canceled) holds.
		cause := runErr
		if cause == nil {
			cause = ctxErr
		}
		if errors.Is(ctxErr, context.DeadlineExceeded) {
			return &Error{Kind: KindTimeout, Command: command, Cause: cause}
		}
		return &Error{Kind: KindCancelled, Command: command, Cause: cause}
	}
	if errors.Is(runErr, ErrDirMissing) {
		return &Error{Kind: KindNotARepository, Command: command, Cause: ErrDirMissing}
	}
	if runErr != nil {
		return &Error{Kind: KindUnknown, Command: command, Cause: runErr}
	}
	if res.ExitCode == 0 {
		return nil
	}
	stderr := string(res.Stderr)
	lower := strings.ToLower(stderr)
	kind := KindUnknown
	for _, needle := range notARepoNeedles {
		if strings.Contains(lower, needle) {
			kind = KindNotARepository
			break
		}
	}
	if kind == KindUnknown {
		for _, needle := range permissionNeedles {
			if strings.Contains(lower, needle) {
				kind = KindPermissionDenied
				break
			}
		}
	}
	return &Error{Kind: kind, Command: command, ExitCode: res.ExitCode, Stderr: strings.TrimSpace(stderr)}
}
