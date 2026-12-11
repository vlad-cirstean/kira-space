package client

import (
	"bufio"
	"context"
	"errors"
	"io"
	"path/filepath"
	"strings"
	"sync"
	"syscall"
	"testing"
	"time"

	"github.com/cenkalti/backoff/v5"
	"github.com/kirathecat/kira-studio/internal/runner/daemon"
	"github.com/kirathecat/kira-studio/internal/runner/journal"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
	"github.com/kirathecat/kira-studio/internal/runner/transport"
)

type memStore struct {
	mu   sync.Mutex
	seqs map[string]uint64
}

func (m *memStore) LastSeq(id string) (uint64, error) {
	m.mu.Lock()
	defer m.mu.Unlock()
	return m.seqs[id], nil
}

func (m *memStore) SetLastSeq(id string, seq uint64) error {
	m.mu.Lock()
	defer m.mu.Unlock()
	if m.seqs == nil {
		m.seqs = map[string]uint64{}
	}
	m.seqs[id] = max(m.seqs[id], seq)
	return nil
}

// cutter is a transport that remembers its newest link so a test can kill it.
type cutter struct {
	transport.Transport
	mu   sync.Mutex
	last transport.Link
}

func (c *cutter) Dial(ctx context.Context) (transport.Link, error) {
	l, err := c.Transport.Dial(ctx)
	c.mu.Lock()
	c.last = l
	c.mu.Unlock()
	return l, err
}

func (c *cutter) cut() {
	c.mu.Lock()
	defer c.mu.Unlock()
	_ = c.last.Close()
}

func startDaemon(t *testing.T, state string) *daemon.Server {
	t.Helper()
	s, err := daemon.Start(daemon.ServerConfig{State: state, Version: "test", Sessions: daemon.Config{DrainGrace: 500 * time.Millisecond}})
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = s.Close() })
	return s
}

func newClient(t *testing.T, tr transport.Transport, st SeqStore, mut func(*Config)) (*Client, *stateLog) {
	t.Helper()
	log := &stateLog{}
	cfg := Config{
		Transport: tr, Store: st, Options: Options{KiraVersion: "test"}, OfflineAfter: 2, OnState: log.add,
		Backoff: func() backoff.BackOff { return backoff.NewConstantBackOff(5 * time.Millisecond) },
	}
	if mut != nil {
		mut(&cfg)
	}
	c := New(cfg)
	t.Cleanup(c.Close)
	return c, log
}

type stateLog struct {
	mu  sync.Mutex
	got []State
}

func (l *stateLog) add(s State, _ error) {
	l.mu.Lock()
	l.got = append(l.got, s)
	l.mu.Unlock()
}

func (l *stateLog) has(s State) bool {
	l.mu.Lock()
	defer l.mu.Unlock()
	for _, g := range l.got {
		if g == s {
			return true
		}
	}
	return false
}

func waitFor(t *testing.T, what string, ok func() bool) {
	t.Helper()
	deadline := time.Now().Add(10 * time.Second)
	for !ok() {
		if time.Now().After(deadline) {
			t.Fatalf("timed out waiting for %s", what)
		}
		time.Sleep(5 * time.Millisecond)
	}
}

func pipeSpec(id, script string) proto.SpawnSpec {
	return proto.SpawnSpec{Session: id, Mode: proto.ModePipe, Argv: []string{"sh", "-c", script}}
}

type recorder struct {
	mu   sync.Mutex
	recs []proto.Record
}

func (r *recorder) Apply(rec *proto.Record) error {
	r.mu.Lock()
	r.recs = append(r.recs, *rec)
	r.mu.Unlock()
	return nil
}

func (r *recorder) count() int {
	r.mu.Lock()
	defer r.mu.Unlock()
	return len(r.recs)
}

// A link cut mid-session reconnects, reattaches from last+1, and the handler still sees every
// seq once, in order, ending with the exit.
func TestReconnectResumesWithoutGapsOrRepeats(t *testing.T) {
	state := t.TempDir()
	startDaemon(t, state)
	tr := &cutter{Transport: transport.UnixSocket{Path: daemon.SockPath(state)}}
	store := &memStore{}
	c, states := newClient(t, tr, store, nil)

	ctx := context.Background()
	if _, err := c.Start(ctx, pipeSpec("s1", `for i in 1 2 3 4 5 6 7 8 9 10; do echo line$i; sleep 0.05; done`)); err != nil {
		t.Fatal(err)
	}
	rec := &recorder{}
	s, err := c.Open("s1", rec)
	if err != nil {
		t.Fatal(err)
	}
	waitFor(t, "first records", func() bool { return rec.count() >= 3 })
	tr.cut()
	select {
	case <-s.Done():
	case <-time.After(10 * time.Second):
		t.Fatal("session never ended")
	}
	if s.Err() != nil {
		t.Fatalf("session error: %v", s.Err())
	}
	if !states.has(StateReconnecting) {
		t.Fatal("never reconnecting")
	}
	for i, r := range rec.recs {
		if r.Seq != uint64(i+1) {
			t.Fatalf("record %d has seq %d: gap or repeat", i, r.Seq)
		}
	}
	if last := rec.recs[len(rec.recs)-1]; last.Kind != uint8(journal.KindExit) || s.Last() != last.Seq {
		t.Fatalf("last record kind %d seq %d, session last %d", last.Kind, last.Seq, s.Last())
	}
	if got, _ := store.LastSeq("s1"); got != s.Last() {
		t.Fatalf("stored seq %d, session %d", got, s.Last())
	}
}

// Replayed and stale seqs never reach the handler; the stored seq never moves back.
func TestApplyDropsSeenSeqs(t *testing.T) {
	store := &memStore{}
	rec := &recorder{}
	c := &Client{cfg: Config{Store: store}}
	s := &Session{c: c, id: "s", h: rec, last: 5, done: make(chan struct{})}
	st := &AttachStream{st: nopRW{}, br: bufio.NewReader(strings.NewReader(""))}
	acks := 0
	for _, seq := range []uint64{5, 3, 6, 6, 4, 8} {
		s.apply(st, &proto.Record{Session: "s", Seq: seq}, &acks, false)
	}
	var got []uint64
	for _, r := range rec.recs {
		got = append(got, r.Seq)
	}
	if len(got) != 2 || got[0] != 6 || got[1] != 8 {
		t.Fatalf("applied %v, want [6 8]", got)
	}
	if seq, _ := store.LastSeq("s"); seq != 8 || s.Last() != 8 {
		t.Fatalf("stored %d, session %d, want 8", seq, s.Last())
	}
}

type nopRW struct{}

func (nopRW) Read([]byte) (int, error)    { return 0, io.EOF }
func (nopRW) Write(b []byte) (int, error) { return len(b), nil }
func (nopRW) Close() error                { return nil }

// With no daemon the client goes offline and keeps dialing; the daemon appearing brings it back.
func TestOfflineThenConnected(t *testing.T) {
	state := t.TempDir()
	c, states := newClient(t, transport.UnixSocket{Path: filepath.Join(state, daemon.SockFile)}, &memStore{}, nil)
	waitFor(t, "offline", func() bool { st, _ := c.State(); return st == StateOffline })
	if _, err := c.live(); !errors.Is(err, ErrNotLinked) {
		t.Fatalf("live while offline = %v", err)
	}
	startDaemon(t, state)
	ctx, cancel := context.WithTimeout(context.Background(), 10*time.Second)
	defer cancel()
	conn, err := c.Wait(ctx)
	if err != nil {
		t.Fatal(err)
	}
	if conn.Info().RunnerVersion != "test" || !states.has(StateOffline) {
		t.Fatalf("info %+v", conn.Info())
	}
}

// A runner that refuses our proto is permanent: failed state, open sessions end, no retry loop.
func TestVersionMismatchFails(t *testing.T) {
	state := t.TempDir()
	startDaemon(t, state)
	c, _ := newClient(t, transport.UnixSocket{Path: daemon.SockPath(state)}, &memStore{}, func(cfg *Config) {
		cfg.Options.Proto, cfg.Options.MinProto = 99, 99
	})
	waitFor(t, "failed", func() bool { st, _ := c.State(); return st == StateFailed })
	var rej *proto.RejectError
	if _, err := c.Open("x", HandlerFunc(func(*proto.Record) error { return nil })); !errors.As(err, &rej) {
		t.Fatalf("Open on failed client = %v, want reject", err)
	}
}

// A second client attaching the same session ends the first with ErrSuperseded. Forget refuses a
// running session and works after exit.
func TestSupersedeAndForget(t *testing.T) {
	state := t.TempDir()
	startDaemon(t, state)
	tr := transport.UnixSocket{Path: daemon.SockPath(state)}
	a, _ := newClient(t, tr, &memStore{}, nil)
	b, _ := newClient(t, tr, &memStore{}, nil)
	ctx := context.Background()
	if _, err := a.Start(ctx, pipeSpec("s1", `sleep 0.3`)); err != nil {
		t.Fatal(err)
	}
	if sp, err := a.Start(ctx, pipeSpec("s1", `sleep 0.3`)); err != nil || sp.Created {
		t.Fatalf("second Spawn = %+v, %v; want existing session", sp, err)
	}
	sa, err := a.Open("s1", &recorder{})
	if err != nil {
		t.Fatal(err)
	}
	if _, err := a.Open("s1", &recorder{}); !errors.Is(err, ErrOpen) {
		t.Fatalf("double Open = %v", err)
	}
	waitFor(t, "first attach", func() bool { return sa.Last() > 0 })
	rb := &recorder{}
	sb, err := b.Open("s1", rb)
	if err != nil {
		t.Fatal(err)
	}
	<-sa.Done()
	if !errors.Is(sa.Err(), ErrSuperseded) {
		t.Fatalf("first client ended with %v, want superseded", sa.Err())
	}
	var pe *proto.Error
	if err := b.Forget(ctx, "s1"); !errors.As(err, &pe) || pe.Code != proto.CodeConflict {
		t.Fatalf("Forget running = %v, want conflict", err)
	}
	<-sb.Done()
	if sb.Err() != nil {
		t.Fatal(sb.Err())
	}
	if err := sb.Forget(ctx); err != nil {
		t.Fatal(err)
	}
	if err := sb.Forget(ctx); err != nil { // already gone counts as done
		t.Fatal(err)
	}
	if list, err := b.List(ctx); err != nil || len(list) != 0 {
		t.Fatalf("List after Forget = %v, %v", list, err)
	}
}

func (r *recorder) saw(b string) bool {
	r.mu.Lock()
	defer r.mu.Unlock()
	for _, rec := range r.recs {
		if strings.Contains(string(rec.Payload), b) {
			return true
		}
	}
	return false
}

// Input, close-input, resize, signal, hook env and hook reply reach the runner through a live
// session; an explicit Close detaches without touching the agent.
func TestSessionControls(t *testing.T) {
	state := t.TempDir()
	startDaemon(t, state)
	c, _ := newClient(t, transport.UnixSocket{Path: daemon.SockPath(state)}, &memStore{}, nil)
	ctx := context.Background()

	if _, err := c.Start(ctx, proto.SpawnSpec{Session: "cat", Mode: proto.ModePipe, Argv: []string{"cat"}}); err != nil {
		t.Fatal(err)
	}
	rec := &recorder{}
	cat, err := c.Open("cat", rec)
	if err != nil {
		t.Fatal(err)
	}
	if cat.ID() != "cat" {
		t.Fatalf("ID %q", cat.ID())
	}
	if err := cat.Input([]byte("hello\n")); err != nil {
		t.Fatal(err)
	}
	waitFor(t, "echoed input", func() bool { return rec.saw("hello") })
	if err := cat.CloseInput(); err != nil {
		t.Fatal(err)
	}
	<-cat.Done()
	if cat.Err() != nil {
		t.Fatal(cat.Err())
	}

	spec := proto.SpawnSpec{Session: "pty", Mode: proto.ModePTY, Argv: []string{"sleep", "30"}, Cols: 80, Rows: 24}
	if _, err := c.Start(ctx, spec); err != nil {
		t.Fatal(err)
	}
	pty, err := c.Open("pty", &recorder{})
	if err != nil {
		t.Fatal(err)
	}
	if err := pty.Resize(100, 30); err != nil {
		t.Fatal(err)
	}
	if err := pty.HookReply(1, []byte("{}")); err != nil { // no waiting hook: the daemon drops it
		t.Fatal(err)
	}
	env, err := c.HookEnv(ctx, "pty")
	if err != nil || env.Socket == "" || env.Token == "" {
		t.Fatalf("HookEnv = %+v, %v", env, err)
	}
	if err := pty.Signal(int(syscall.SIGTERM)); err != nil {
		t.Fatal(err)
	}
	<-pty.Done()

	if _, err := c.Start(ctx, pipeSpec("quiet", `sleep 30`)); err != nil {
		t.Fatal(err)
	}
	q, err := c.Open("quiet", &recorder{})
	if err != nil {
		t.Fatal(err)
	}
	q.Close()
	<-q.Done()
	if !errors.Is(q.Err(), ErrClosed) {
		t.Fatalf("closed session Err = %v", q.Err())
	}
	if list, err := c.List(ctx); err != nil || !slicesAnyRunning(list, "quiet") {
		t.Fatalf("agent must outlive Close: %v, %v", list, err)
	}
	if got := StateOffline.String(); got != "offline" {
		t.Fatalf("State string %q", got)
	}
}

func slicesAnyRunning(list []proto.SessionInfo, id string) bool {
	for _, s := range list {
		if s.Session == id && s.Running {
			return true
		}
	}
	return false
}
