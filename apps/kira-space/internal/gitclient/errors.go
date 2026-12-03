package gitclient

import (
	"context"
	"errors"
	"strconv"
	"strings"
)

// ErrorKind classifies exit code and stderr; grows with porcelain operations.
type ErrorKind string

const (
	// KindNotARepository: rev-parse run outside any git repository.
	KindNotARepository ErrorKind = "notARepository"
	// KindPermissionDenied — git or a touched path refused access.
	KindPermissionDenied ErrorKind = "permissionDenied"
	// KindCancelled — context.Canceled: the caller gave up, not a failure.
	KindCancelled ErrorKind = "cancelled"
	// KindTimeout — context.DeadlineExceeded.
	KindTimeout ErrorKind = "timeout"
	// KindUnknown: any other nonzero exit or spawn failure; Message keeps stderr or the spawn
	// error.
	KindUnknown ErrorKind = "unknown"
)

// ErrDirMissing is Start's refusal to spawn in a vanished directory; Classify maps it to
// KindNotARepository.
var ErrDirMissing = errors.New("working directory no longer exists")

// Error is gitclient's error type; Classify reads Command/ExitCode/Stderr.
type Error struct {
	Kind     ErrorKind
	Command  []string
	ExitCode int
	Stderr   string
	Cause    error
}

// Error returns a one-line summary: argv, kind and the first non-empty stderr line or exit code;
// raw stderr never crosses the wire.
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

// KindOf reports err's ErrorKind via errors.As.
func KindOf(err error) (ErrorKind, bool) {
	var e *Error
	if errors.As(err, &e) {
		return e.Kind, true
	}
	return "", false
}

// notARepoNeedles are stable stderr substrings across the 2.38 floor; wording varies by platform,
// so no full-sentence match.
var notARepoNeedles = []string{
	"not a git repository",
}

var permissionNeedles = []string{
	"permission denied",
	"operation not permitted",
}

// Classify turns a spawn outcome into an Error; ctx is checked first so a killed run classifies as
// KindCancelled.
func Classify(ctx context.Context, command []string, res Result, runErr error) error {
	if ctxErr := ctx.Err(); ctxErr != nil {
		// A process that exited 0 just before cancel leaves runErr nil; the cause must still unwrap
		// to the context error.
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
