// Package testx holds test helpers several packages redeclared: condition poll, liveness check,
// *ipcerr.Error unwrap, *string-to-any projection and a git-on-PATH skip guard.
package testx

import (
	"errors"
	"os/exec"
	"runtime"
	"strings"
	"syscall"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// WaitUntil polls cond every 5ms until it reports true or timeout elapses, failing the test
// otherwise.
func WaitUntil(t *testing.T, timeout time.Duration, cond func() bool) {
	t.Helper()
	WaitNamed(t, timeout, "condition", cond)
}

// WaitNamed is WaitUntil with the awaited thing named in the failure.
func WaitNamed(t *testing.T, timeout time.Duration, what string, cond func() bool) {
	t.Helper()
	deadline := time.Now().Add(timeout)
	for time.Now().Before(deadline) {
		if cond() {
			return
		}
		time.Sleep(5 * time.Millisecond)
	}
	if !cond() {
		t.Fatalf("%s not met within %s", what, timeout)
	}
}

// ProcessAlive reports whether pid is still running, via a signal-0 probe. keepawake's and
// preconnect's own processAlive, byte-identical.
func ProcessAlive(pid int) bool {
	return syscall.Kill(pid, 0) == nil
}

// AsIpcErr asserts err is an *ipcerr.Error and returns it, failing the test otherwise.
// connections's and secrets's own asIpcErr, byte-identical.
func AsIpcErr(t *testing.T, err error) *ipcerr.Error {
	t.Helper()
	var ie *ipcerr.Error
	if !errors.As(err, &ie) {
		t.Fatalf("error %v (%T) is not an *ipcerr.Error", err, err)
	}
	return ie
}

// DerefOrNil projects a *string to any: nil stays nil, a non-nil pointer becomes its pointee.
// connections's and gitreview's own derefOrNil, byte-identical.
func DerefOrNil(s *string) any {
	if s == nil {
		return nil
	}
	return *s
}

// SkipWithoutGit skips the test unless git is on PATH.
func SkipWithoutGit(t *testing.T) {
	t.Helper()
	if _, err := exec.LookPath("git"); err != nil {
		t.Skip("git not on PATH")
	}
}

// WaitBlocked polls until at least n goroutines sit in the given blocked state ("chan receive",
// "select", ...) with frame (a substring such as "(*Service).abortInFlight") in their stack. It
// stands in for a sleep where the code under test exposes no "waiter has joined" signal.
func WaitBlocked(t *testing.T, timeout time.Duration, state, frame string, n int) {
	t.Helper()
	WaitUntil(t, timeout, func() bool { return blockedGoroutines(state, frame) >= n })
}

func blockedGoroutines(state, frame string) int {
	buf := make([]byte, 1<<20)
	for {
		m := runtime.Stack(buf, true)
		if m < len(buf) {
			buf = buf[:m]
			break
		}
		buf = make([]byte, 2*len(buf))
	}
	count := 0
	for _, g := range strings.Split(string(buf), "\n\n") {
		header, _, _ := strings.Cut(g, "\n")
		if strings.Contains(header, "["+state) && strings.Contains(g, frame) {
			count++
		}
	}
	return count
}
