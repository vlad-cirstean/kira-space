package gitprepare

import (
	"context"
	"fmt"
	"os"
	"path/filepath"
	"sync"
	"syscall"
	"testing"
	"time"
)

func TestRun_CancellationSendsExactlyOneImmediateSIGKILL_EscalationTimerNeverFires(t *testing.T) {
	oldDelay := gracefulStopDelay
	gracefulStopDelay = 100 * time.Millisecond
	t.Cleanup(func() { gracefulStopDelay = oldDelay })

	var mu sync.Mutex
	var sigkillCalls int
	var firstSigkillAt time.Time
	oldKillGroup := killGroup
	killGroup = func(pid int, sig syscall.Signal) error {
		if sig == syscall.SIGKILL {
			mu.Lock()
			sigkillCalls++
			if sigkillCalls == 1 {
				firstSigkillAt = time.Now()
			}
			mu.Unlock()
		}
		return oldKillGroup(pid, sig)
	}
	t.Cleanup(func() { killGroup = oldKillGroup })

	ctx, cancel := context.WithCancel(context.Background())
	dir := t.TempDir()
	done := make(chan struct{})
	go func() {
		_, _ = NewOSRunner().Run(ctx, Spec{
			Timeout: DefaultPrepareTimeout,
			Shell:   "/bin/sh", Script: "sleep 30", Dir: dir, Env: []string{"PATH=/usr/bin:/bin"},
		})
		close(done)
	}()

	time.Sleep(50 * time.Millisecond) // let the script actually be sleeping before cancelling.
	cancelledAt := time.Now()
	cancel()

	select {
	case <-done:
	case <-time.After(2 * time.Second):
		t.Fatal("Run did not return after cancellation")
	}

	// Wait comfortably past the (now-defused) delayed escalation window and confirm exactly one
	// SIGKILL was attempted, promptly — never a second, later one from the delayed timer.
	time.Sleep(3 * gracefulStopDelay)
	mu.Lock()
	defer mu.Unlock()
	if sigkillCalls != 1 {
		t.Fatalf("SIGKILL attempted %d time(s), want exactly 1 (F8's own immediate kill; the delayed "+
			"escalation timer must still never separately fire)", sigkillCalls)
	}
	if elapsed := firstSigkillAt.Sub(cancelledAt); elapsed >= gracefulStopDelay {
		t.Fatalf("the one SIGKILL landed %s after cancellation, want well under gracefulStopDelay (%s) — "+
			"this must be F8's own immediate kill, not the delayed escalation timer", elapsed, gracefulStopDelay)
	}
}

func TestRun_DescendantIgnoringSIGTERMIsKilledPromptlyAfterCancel(t *testing.T) {
	oldDelay := gracefulStopDelay
	gracefulStopDelay = 100 * time.Millisecond
	t.Cleanup(func() { gracefulStopDelay = oldDelay })

	dir := t.TempDir()
	counterFile := filepath.Join(dir, "counter")
	script := fmt.Sprintf(
		`(trap '' TERM; i=0; while :; do i=$((i+1)); printf '%%s' "$i" > %q; sleep 0.02; done) &`,
		counterFile,
	)

	ctx, cancel := context.WithCancel(context.Background())
	done := make(chan struct{})
	go func() {
		_, _ = NewOSRunner().Run(ctx, Spec{Timeout: DefaultPrepareTimeout, Shell: "/bin/sh", Script: script, Dir: dir, Env: []string{"PATH=/usr/bin:/bin"}})
		close(done)
	}()

	// Wait for the counter loop to actually start before cancelling.
	readCounter := func() (int, bool) {
		b, err := os.ReadFile(counterFile)
		if err != nil || len(b) == 0 {
			return 0, false
		}
		var n int
		if _, serr := fmt.Sscanf(string(b), "%d", &n); serr != nil {
			return 0, false
		}
		return n, true
	}
	deadline := time.Now().Add(2 * time.Second)
	for {
		if _, ok := readCounter(); ok {
			break
		}
		if time.Now().After(deadline) {
			t.Fatal("the counter file never appeared — the backgrounded descendant never started")
		}
		time.Sleep(5 * time.Millisecond)
	}

	cancel()
	select {
	case <-done:
	case <-time.After(2 * time.Second):
		t.Fatal("Run did not return after cancellation")
	}

	afterReturn, _ := readCounter()
	time.Sleep(200 * time.Millisecond) // comfortably past several of the descendant's own 20ms ticks.
	afterGrace, _ := readCounter()
	if afterGrace > afterReturn {
		t.Fatalf("counter kept advancing (%d -> %d) after Run returned — the SIGTERM-ignoring "+
			"descendant is still running past the documented hard timeout", afterReturn, afterGrace)
	}
}

func TestRun_BackgroundChildHoldingPipesReturnsIncompleteResult(t *testing.T) {
	oldDelay := gracefulStopDelay
	gracefulStopDelay = 100 * time.Millisecond
	t.Cleanup(func() { gracefulStopDelay = oldDelay })

	dir := t.TempDir()
	res, err := NewOSRunner().Run(context.Background(), Spec{
		Timeout: DefaultPrepareTimeout,
		Shell:   "/bin/sh", LoginShell: false, Script: "echo hello; (sleep 5 &); exit 0",
		Dir: dir, Env: []string{"PATH=/usr/bin:/bin"},
	})
	if err != nil {
		t.Fatalf("Run returned an error %v, want a normal (if incomplete) result — the transcript must not be discarded", err)
	}
	if res.ExitCode != 0 {
		t.Fatalf("ExitCode = %d, want 0 (the script itself exited cleanly)", res.ExitCode)
	}
	if res.TimedOut || res.Cancelled {
		t.Fatalf("TimedOut=%v Cancelled=%v, want both false — WaitDelay is not a script timeout", res.TimedOut, res.Cancelled)
	}
	if !res.Incomplete {
		t.Fatal("Incomplete = false, want true — a background child still held stdout/stderr open")
	}
}
