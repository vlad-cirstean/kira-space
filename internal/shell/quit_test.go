package shell_test

import (
	"bytes"
	"log/slog"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/internal/appevent"
	"github.com/kirathecat/kira-studio/internal/shell"
)

// quitEmitter records every Emit call; recording all channels makes a wrong-channel bug visible.
type quitEmitter struct {
	mu     sync.Mutex
	events []string
}

func (e *quitEmitter) Emit(name string, _ any) {
	e.mu.Lock()
	defer e.mu.Unlock()
	e.events = append(e.events, name)
}

// EmitTo and EmitFocused record like Emit; Quitter only calls Broadcast, so no case drives them.
func (e *quitEmitter) EmitTo(_ string, name string, _ any) {
	e.mu.Lock()
	defer e.mu.Unlock()
	e.events = append(e.events, name)
}

func (e *quitEmitter) EmitFocused(name string, _ any) {
	e.mu.Lock()
	defer e.mu.Unlock()
	e.events = append(e.events, name)
}

func (e *quitEmitter) names() []string {
	e.mu.Lock()
	defer e.mu.Unlock()
	out := make([]string, len(e.events))
	copy(out, e.events)
	return out
}

// order records the sequence beforeFlush and teardown ran in, from any goroutine.
type order struct {
	mu  sync.Mutex
	seq []string
}

func (o *order) record(name string) {
	o.mu.Lock()
	defer o.mu.Unlock()
	o.seq = append(o.seq, name)
}

func (o *order) snapshot() []string {
	o.mu.Lock()
	defer o.mu.Unlock()
	out := make([]string, len(o.seq))
	copy(out, o.seq)
	return out
}

func newTestQuitter(timeout time.Duration, keys []string) (q *shell.Quitter, emitter *quitEmitter, ord *order, teardownDone chan struct{}) {
	emitter = &quitEmitter{}
	events := appevent.NewEvents(emitter)
	ord = &order{}
	done := make(chan struct{})

	beforeFlush := sync.OnceFunc(func() { ord.record("beforeFlush") })
	teardown := sync.OnceFunc(func() {
		ord.record("teardown")
		close(done)
	})

	q = shell.NewQuitter(events, beforeFlush, teardown, timeout, func() []string { return keys })
	q.Attach(testApp)
	return q, emitter, ord, done
}

// newTestQuitter1 is newTestQuitter with the single-window shape most cases need.
func newTestQuitter1(timeout time.Duration) (q *shell.Quitter, emitter *quitEmitter, ord *order, teardownDone chan struct{}) {
	return newTestQuitter(timeout, []string{"main"})
}

func waitFor(t *testing.T, ch <-chan struct{}, within time.Duration, what string) {
	t.Helper()
	select {
	case <-ch:
	case <-time.After(within):
		t.Fatalf("%s did not happen within %s", what, within)
	}
}

// TestFlushAckCompletesTeardown covers the ack arm of flushThenQuit's select: ack beats the
// timeout, both teardown halves run in order.
func TestFlushAckCompletesTeardown(t *testing.T) {
	q, emitter, ord, done := newTestQuitter1(200 * time.Millisecond)

	start := time.Now()
	q.ShouldQuit()

	// Wait for beforeFlush to emit before acking.
	deadline := time.Now().Add(time.Second)
	for len(emitter.names()) == 0 && time.Now().Before(deadline) {
		time.Sleep(time.Millisecond)
	}
	if got := ord.snapshot(); len(got) != 1 || got[0] != "beforeFlush" {
		t.Fatalf("order before the ack = %v, want [beforeFlush]", got)
	}

	q.Flushed("main")
	waitFor(t, done, time.Second, "teardown")
	elapsed := time.Since(start)

	if elapsed >= 200*time.Millisecond {
		t.Errorf("elapsed %s, want well under the 200ms timeout — the ack must short-circuit it", elapsed)
	}
	if got := ord.snapshot(); len(got) != 2 || got[0] != "beforeFlush" || got[1] != "teardown" {
		t.Errorf("order = %v, want [beforeFlush teardown]", got)
	}
}

// TestFlushTimeoutStillTearsDown covers the timeout arm: a renderer that never acks cannot keep the
// app alive.
func TestFlushTimeoutStillTearsDown(t *testing.T) {
	var logs bytes.Buffer
	prev := slog.Default()
	slog.SetDefault(slog.New(slog.NewTextHandler(&logs, nil)))
	t.Cleanup(func() { slog.SetDefault(prev) })

	q, _, ord, done := newTestQuitter1(30 * time.Millisecond)

	start := time.Now()
	q.ShouldQuit()
	waitFor(t, done, time.Second, "teardown")
	elapsed := time.Since(start)

	if elapsed < 30*time.Millisecond {
		t.Errorf("teardown ran after %s, want at least the 30ms timeout", elapsed)
	}
	if got := ord.snapshot(); len(got) != 2 || got[0] != "beforeFlush" || got[1] != "teardown" {
		t.Errorf("order = %v, want [beforeFlush teardown]", got)
	}
	if !strings.Contains(logs.String(), "quit flush timed out") {
		t.Errorf("log output = %q, want it to contain \"quit flush timed out\"", logs.String())
	}
}

// TestSecondShouldQuitReturnsTrue covers the started/done CAS handshake: concurrent ShouldQuit
// calls start one flush and decline; only the post-teardown pass returns true. None may block:
// ShouldQuit runs on the thread the ack arrives on.
func TestSecondShouldQuitReturnsTrue(t *testing.T) {
	q, emitter, _, done := newTestQuitter1(time.Second)

	var wg sync.WaitGroup
	results := make([]bool, 10)
	for i := range results {
		wg.Add(1)
		go func(i int) {
			defer wg.Done()
			results[i] = q.ShouldQuit()
		}(i)
	}
	wg.Wait()
	for i, got := range results {
		if got {
			t.Errorf("concurrent ShouldQuit()[%d] = true, want false (flush not yet complete)", i)
		}
	}

	deadline := time.Now().Add(time.Second)
	for len(emitter.names()) == 0 && time.Now().Before(deadline) {
		time.Sleep(time.Millisecond)
	}

	q.Flushed("main")
	waitFor(t, done, time.Second, "teardown")

	if !q.ShouldQuit() {
		t.Error("ShouldQuit() after teardown = false, want true")
	}
}

// TestQuitWaitsForEveryWindowAck: teardown waits for every live window's ack or the timeout. A
// single closed channel let the first ack release teardown while another window's tabsSave still
// ran, racing db.Close().
func TestQuitWaitsForEveryWindowAck(t *testing.T) {
	t.Run("one ack does not release; both do", func(t *testing.T) {
		q, emitter, _, done := newTestQuitter(time.Second, []string{"win-a", "win-b"})

		q.ShouldQuit()

		deadline := time.Now().Add(time.Second)
		for len(emitter.names()) == 0 && time.Now().Before(deadline) {
			time.Sleep(time.Millisecond)
		}

		q.Flushed("win-a")
		select {
		case <-done:
			t.Fatal("teardown ran after only one of two windows acked")
		case <-time.After(50 * time.Millisecond):
		}

		// An unknown key must stay a no-op: no release, no panic.
		q.Flushed("not-a-real-window")
		select {
		case <-done:
			t.Fatal("teardown ran after an ack for an unregistered window key")
		case <-time.After(50 * time.Millisecond):
		}

		q.Flushed("win-b")
		waitFor(t, done, time.Second, "teardown")
	})

	t.Run("timeout releases with one window still outstanding", func(t *testing.T) {
		var logs bytes.Buffer
		prev := slog.Default()
		slog.SetDefault(slog.New(slog.NewTextHandler(&logs, nil)))
		t.Cleanup(func() { slog.SetDefault(prev) })

		q, emitter, _, done := newTestQuitter(30*time.Millisecond, []string{"win-a", "win-b"})

		q.ShouldQuit()
		deadline := time.Now().Add(time.Second)
		for len(emitter.names()) == 0 && time.Now().Before(deadline) {
			time.Sleep(time.Millisecond)
		}
		q.Flushed("win-a") // only one of two acked: the other must not block teardown forever
		waitFor(t, done, time.Second, "teardown")

		if !strings.Contains(logs.String(), "quit flush timed out") {
			t.Errorf("log output = %q, want it to contain \"quit flush timed out\"", logs.String())
		}
	})
}
