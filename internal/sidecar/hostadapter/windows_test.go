package hostadapter_test

import (
	"context"
	"errors"
	"slices"
	"sync"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/internal/shell"
	"github.com/kirathecat/kira-studio/internal/sidecar/hostadapter"
	"github.com/kirathecat/kira-studio/internal/sidecar/hostcall"
	"github.com/kirathecat/kira-studio/internal/terminal"
)

type fakeHost struct {
	mu     sync.Mutex
	calls  []string
	refuse string
	slow   string
}

func (h *fakeHost) Call(_ context.Context, method string, _, result any) error {
	h.mu.Lock()
	defer h.mu.Unlock()
	h.calls = append(h.calls, method)
	if method == h.slow {
		return context.DeadlineExceeded
	}
	if method == h.refuse {
		return errors.New("refused")
	}
	if r, ok := result.(*hostcall.WindowResult); ok {
		r.Found = true
	}
	return nil
}

type fakeRepo struct {
	mu      sync.Mutex
	deleted []string
	bounds  map[string]shell.WindowBounds
}

func (r *fakeRepo) SetBounds(key string, b shell.WindowBounds) error {
	r.mu.Lock()
	defer r.mu.Unlock()
	r.bounds[key] = b
	return nil
}
func (r *fakeRepo) List() ([]shell.WindowRecord, error) { return nil, nil }
func (r *fakeRepo) Create(shell.WindowRecord) error     { return nil }
func (r *fakeRepo) Delete(key string) error {
	r.mu.Lock()
	defer r.mu.Unlock()
	r.deleted = append(r.deleted, key)
	return nil
}

type signals struct {
	mu   sync.Mutex
	sent []string
}

func (s *signals) SignalTo(key, channel string) {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.sent = append(s.sent, key+" "+channel)
}
func (s *signals) Signal(string)    {}
func (s *signals) Broadcast(string) {}

type fixture struct {
	host      *fakeHost
	repo      *fakeRepo
	signals   *signals
	lifecycle shell.Lifecycle
	windows   *hostadapter.Windows
	pressed   []string
}

func newFixture() *fixture {
	f := &fixture{host: &fakeHost{}, repo: &fakeRepo{bounds: map[string]shell.WindowBounds{}}, signals: &signals{}}
	registry := shell.NewWindowRegistry()
	f.lifecycle = shell.Lifecycle{
		Windows: registry, CloseFlush: shell.NewCloseFlushCoordinator(f.signals),
		Quitter:  shell.NewQuitter(f.signals, func() {}, func() {}, time.Second, registry.Keys),
		Terminal: terminal.NewRegistry(), Repo: f.repo,
	}
	f.windows = hostadapter.NewWindows(hostadapter.WindowsDeps{
		Host: f.host, Lifecycle: f.lifecycle, StartedAt: time.Now(),
		Shortcut: func(a string) { f.pressed = append(f.pressed, a) },
	})
	return f
}

func (f *fixture) report(event hostcall.WindowEvent, key string) <-chan hostcall.CloseAction {
	answers := make(chan hostcall.CloseAction, 1)
	f.windows.Report(hostcall.WindowState{Event: event, Key: key}, func(v any) {
		answers <- v.(hostcall.CloseAnswer).Action
	})
	return answers
}

// closing answers once the page acked its flush.
func (f *fixture) closing(t *testing.T, key string) hostcall.CloseAction {
	t.Helper()
	answer := f.report(hostcall.WindowClosing, key)
	select {
	case a := <-answer:
		return a
	case <-time.After(20 * time.Millisecond):
	}
	f.lifecycle.CloseFlush.Ack(key)
	select {
	case a := <-answer:
		return a
	case <-time.After(time.Second):
		t.Fatal("no answer to closing")
		return ""
	}
}

func TestWindowState(t *testing.T) {
	f := newFixture()
	f.windows.Open(hostcall.WindowNormal, shell.WindowRecord{Key: "a", Order: 0})
	f.windows.Open(hostcall.WindowTorn, shell.WindowRecord{Key: "b", Order: 1})
	reg := f.lifecycle.Windows

	f.windows.Report(hostcall.WindowState{
		Event: hostcall.WindowMoved, Key: "b", Bounds: &shell.WindowBounds{X: 1, Y: 2, Width: 3, Height: 4},
	}, nil)
	f.report(hostcall.WindowFocused, "b")
	f.report(hostcall.WindowHidden, "a")
	if !reg.Focused("b") || reg.Focused("a") || !reg.AnyFocused() {
		t.Error("focus state")
	}
	for _, g := range reg.Geometry() {
		if g.Key == "a" && !g.Hidden {
			t.Error("a not hidden")
		}
		if g.Key == "b" && (g.Bounds.Width != 3 || g.FocusSeq == 0) {
			t.Errorf("b geometry %+v", g)
		}
	}
	f.report(hostcall.WindowBlurred, "b")
	if reg.AnyFocused() {
		t.Error("still focused")
	}
	f.windows.Report(hostcall.WindowState{Event: hostcall.WindowShortcut, Accelerator: "Ctrl+K"}, nil)
	if !slices.Equal(f.pressed, []string{"Ctrl+K"}) {
		t.Errorf("shortcut presses %v", f.pressed)
	}
}

func TestCloseDecisions(t *testing.T) {
	f := newFixture()
	f.windows.Open(hostcall.WindowNormal, shell.WindowRecord{Key: "a", Order: 0})
	f.windows.Open(hostcall.WindowNormal, shell.WindowRecord{Key: "b", Order: 1})

	f.lifecycle.CloseFlush.SetUnsaved("b", 1)
	if a := f.closing(t, "b"); a != hostcall.CloseHeld {
		t.Fatalf("unsaved files: %s", a)
	}
	f.lifecycle.CloseFlush.Release("b")

	if a := f.closing(t, "b"); a != hostcall.CloseClose {
		t.Fatalf("one of two: %s", a)
	}
	f.report(hostcall.WindowClosed, "b")
	if !slices.Equal(f.repo.deleted, []string{"b"}) || f.lifecycle.Windows.Has("b") {
		t.Fatalf("after closed: deleted %v", f.repo.deleted)
	}

	// The last real window hides and keeps its row, and asks again next time.
	for range 2 {
		if a := f.closing(t, "a"); a != hostcall.CloseHide {
			t.Fatalf("last window: %s", a)
		}
	}
	if !f.lifecycle.Windows.Has("a") || len(f.repo.deleted) != 1 {
		t.Fatal("last window dropped")
	}
	if a := f.closing(t, "gone"); a != hostcall.CloseClose {
		t.Fatalf("unknown window: %s", a)
	}
}

func TestFailedOpenLeavesNoWindow(t *testing.T) {
	f := newFixture()
	f.host.refuse = hostcall.WindowOpen
	f.windows.Open(hostcall.WindowNormal, shell.WindowRecord{Key: "a"})
	if f.lifecycle.Windows.Has("a") || len(f.repo.deleted) != 0 {
		t.Fatal("window kept, or its row dropped")
	}
}

func TestSecondCloseDuringFlushGetsItsOutcome(t *testing.T) {
	f := newFixture()
	f.windows.Open(hostcall.WindowNormal, shell.WindowRecord{Key: "a", Order: 0})
	f.windows.Open(hostcall.WindowNormal, shell.WindowRecord{Key: "b", Order: 1})

	first := f.report(hostcall.WindowClosing, "b")
	second := f.report(hostcall.WindowClosing, "b")
	select {
	case a := <-second:
		t.Fatalf("answered before the flush ended: %s", a)
	case <-time.After(20 * time.Millisecond):
	}
	f.lifecycle.CloseFlush.Ack("b")
	for _, answer := range []<-chan hostcall.CloseAction{first, second} {
		select {
		case a := <-answer:
			if a != hostcall.CloseClose {
				t.Fatalf("answer %s", a)
			}
		case <-time.After(time.Second):
			t.Fatal("no answer to closing")
		}
	}
}

func TestSlowOpenKeepsTheWindow(t *testing.T) {
	f := newFixture()
	f.host.slow = hostcall.WindowOpen
	f.windows.Open(hostcall.WindowNormal, shell.WindowRecord{Key: "a"})
	if !f.lifecycle.Windows.Has("a") {
		t.Fatal("window dropped")
	}
	if a := f.closing(t, "a"); a != hostcall.CloseHide {
		t.Fatalf("late window: %s", a)
	}
}
