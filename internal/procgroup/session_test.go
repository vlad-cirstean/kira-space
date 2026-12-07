package procgroup

import (
	"context"
	"slices"
	"sync"
	"syscall"
	"testing"
	"time"
)

// A timeout sends the group SIGKILL before done runs, so a caller that untracks in done never
// loses a SIGTERM-ignoring member early.
func TestRunSessionKillsBeforeDone(t *testing.T) {
	var mu sync.Mutex
	var events []string
	record := func(e string) {
		mu.Lock()
		defer mu.Unlock()
		events = append(events, e)
	}
	exit, err := RunSession(context.Background(), []string{"sh", "-c", `trap "" TERM; sleep 5`}, Opts{
		Timeout: 100 * time.Millisecond,
		Grace:   100 * time.Millisecond,
		Kill: func(pid int, sig syscall.Signal) error {
			record("kill:" + sig.String())
			return Kill(pid, sig)
		},
		OnStart: func(int) func() { return func() { record("done") } },
	})
	if err != nil {
		t.Fatalf("RunSession: %v", err)
	}
	if !exit.TimedOut || exit.Cancelled {
		t.Fatalf("exit = %+v, want TimedOut only", exit)
	}
	mu.Lock()
	defer mu.Unlock()
	n := len(events)
	if n < 2 || events[n-1] != "done" || events[n-2] != "kill:killed" {
		t.Fatalf("events = %v, want the group SIGKILL right before done", slices.Clone(events))
	}
}
