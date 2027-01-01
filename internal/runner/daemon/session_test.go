package daemon

import (
	"bytes"
	"context"
	"errors"
	"fmt"
	"io"
	"io/fs"
	"net"
	"os"
	"os/exec"
	"path/filepath"
	"runtime"
	"strconv"
	"strings"
	"sync"
	"sync/atomic"
	"syscall"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/internal/runner/journal"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
	"github.com/kirathecat/kira-studio/internal/testx"
)

func newManager(t *testing.T, dir string, mut func(*Config)) *Manager {
	t.Helper()
	cfg := Config{Dir: dir, DrainGrace: 500 * time.Millisecond}
	if mut != nil {
		mut(&cfg)
	}
	m, err := NewManager(cfg)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() {
		if err := m.Close(); err != nil {
			t.Error(err)
		}
	})
	return m
}

func sh(id, mode, script string) proto.SpawnSpec {
	return proto.SpawnSpec{Session: id, Mode: mode, Argv: []string{"sh", "-c", script}}
}

func spawn(t *testing.T, m *Manager, spec proto.SpawnSpec) *Session {
	t.Helper()
	s, created, err := m.Create(spec)
	if err != nil || !created {
		t.Fatalf("spawn: created=%v err=%v", created, err)
	}
	return s
}

// run is one Attach over an in-memory link with its frames collected.
type run struct {
	cancel context.CancelFunc
	fin    chan error
	rdone  chan struct{}

	mu     sync.Mutex
	recs   []proto.Record
	reason string
}

func startAttach(t *testing.T, s *Session, from uint64) *run {
	t.Helper()
	ctx, cancel := context.WithCancel(context.Background())
	c1, c2 := net.Pipe()
	r := &run{cancel: cancel, fin: make(chan error, 1), rdone: make(chan struct{})}
	go func() { r.fin <- s.Attach(ctx, c1, from); _ = c1.Close() }()
	go func() {
		defer close(r.rdone)
		for {
			m, err := proto.ReadFrame(c2)
			if err != nil {
				return
			}
			r.mu.Lock()
			switch v := m.(type) {
			case *proto.Record:
				r.recs = append(r.recs, *v)
			case *proto.Detached:
				r.reason = v.Reason
			}
			r.mu.Unlock()
		}
	}()
	t.Cleanup(func() { cancel(); _ = c2.Close() })
	return r
}

func (r *run) snapshot() ([]proto.Record, string) {
	r.mu.Lock()
	defer r.mu.Unlock()
	return append([]proto.Record(nil), r.recs...), r.reason
}

// finish waits for the stream to end on its own and returns what it carried.
func (r *run) finish(t *testing.T) ([]proto.Record, string, error) {
	t.Helper()
	select {
	case err := <-r.fin:
		<-r.rdone
		recs, reason := r.snapshot()
		return recs, reason, err
	case <-time.After(15 * time.Second):
		t.Fatal("attach did not end")
		return nil, "", nil
	}
}

func assertDense(t *testing.T, recs []proto.Record, first uint64) {
	t.Helper()
	for i, r := range recs {
		if want := first + uint64(i); r.Seq != want {
			t.Fatalf("record %d: seq %d, want %d", i, r.Seq, want)
		}
	}
}

func outputText(recs []proto.Record) string {
	var b bytes.Buffer
	for _, r := range recs {
		if journal.Kind(r.Kind) == journal.KindOutput {
			b.Write(r.Payload)
		}
	}
	return strings.ReplaceAll(b.String(), "\r", "")
}

// A stream that starts while the child is writing carries one dense seq run across the replay and
// live handoff, and equals a later pure replay; a resume from seq k carries exactly the suffix.
func TestAttachHandoffEqualsReplay(t *testing.T) {
	m := newManager(t, t.TempDir(), nil)
	s := spawn(t, m, sh("pty1", proto.ModePTY, `i=0; while [ $i -lt 200 ]; do echo line$i; i=$((i+1)); sleep 0.002; done`))
	live, reason, err := startAttach(t, s, 1).finish(t)
	if err != nil || reason != proto.DetachExited {
		t.Fatalf("live attach: reason=%q err=%v", reason, err)
	}
	assertDense(t, live, 1)
	replay, _, err := startAttach(t, s, 1).finish(t)
	if err != nil || len(replay) != len(live) {
		t.Fatalf("replay: %d records, live %d, err=%v", len(replay), len(live), err)
	}
	for i := range live {
		if live[i].Seq != replay[i].Seq || live[i].Kind != replay[i].Kind || !bytes.Equal(live[i].Payload, replay[i].Payload) {
			t.Fatalf("record %d differs between live and replay", i)
		}
	}
	for i := range 200 {
		if !strings.Contains(outputText(live), fmt.Sprintf("line%d\n", i)) {
			t.Fatalf("line%d missing", i)
		}
	}
	k := live[len(live)/2].Seq
	tail, _, _ := startAttach(t, s, k).finish(t)
	if len(tail) != len(live)-len(live)/2 || tail[0].Seq != k {
		t.Fatalf("resume from %d: %d records", k, len(tail))
	}
	last := live[len(live)-1]
	var e proto.ExitPayload
	if journal.Kind(last.Kind) != journal.KindExit || proto.Decode(last.Payload, &e) != nil || e.Code != 0 {
		t.Fatalf("last record not a clean exit: kind %d", last.Kind)
	}
}

func TestPipeSessionLinesAndExit(t *testing.T) {
	m := newManager(t, t.TempDir(), nil)
	spec := sh("pipe1", proto.ModePipe, `read x; echo got:$x; echo oops >&2; exit 3`)
	// Stdin is written by a goroutine: CloseStdin closes after the write, a CloseInput call could
	// close first.
	spec.Stdin, spec.CloseStdin = []byte("hi\n"), true
	s := spawn(t, m, spec)
	recs, reason, err := startAttach(t, s, 1).finish(t)
	if err != nil || reason != proto.DetachExited {
		t.Fatalf("reason=%q err=%v", reason, err)
	}
	assertDense(t, recs, 1)
	got := map[uint8]string{}
	var exit proto.ExitPayload
	for _, r := range recs {
		switch journal.Kind(r.Kind) {
		case journal.KindLine:
			var l proto.LinePayload
			if err := proto.Decode(r.Payload, &l); err != nil {
				t.Fatal(err)
			}
			got[l.Stream] = string(l.Text)
		case journal.KindExit:
			if err := proto.Decode(r.Payload, &exit); err != nil {
				t.Fatal(err)
			}
		}
	}
	if got[proto.StreamStdout] != "got:hi" || got[proto.StreamStderr] != "oops" || exit.Code != 3 {
		t.Fatalf("lines %v exit %+v", got, exit)
	}
}

type countWriter struct{ n *atomic.Int64 }

func (c countWriter) Write(p []byte) (int, error) { c.n.Add(int64(len(p))); return len(p), nil }

// An attach from an older link of the same client, read after a newer link attached, is stale: it
// ends alone and leaves the live attach running. A different owner still supersedes.
func TestAttachStaleLinkIgnored(t *testing.T) {
	m := newManager(t, t.TempDir(), nil)
	s := spawn(t, m, sh("stale", proto.ModePTY, `while :; do echo x; sleep 0.005; done`))
	var streamed atomic.Int64 // bytes any attach delivered: the first one means it registered
	attachAs := func(owner string, gen uint64) chan error {
		fin := make(chan error, 1)
		c1, c2 := net.Pipe()
		go func() { _, _ = io.Copy(countWriter{&streamed}, c2) }()
		go func() { fin <- s.AttachAs(t.Context(), c1, 1, owner, gen); _ = c1.Close() }()
		t.Cleanup(func() { _ = c2.Close() })
		return fin
	}
	newer := attachAs("a", 2)
	testx.WaitUntil(t, 10*time.Second, func() bool { return streamed.Load() > 0 })
	select {
	case err := <-attachAs("a", 1):
		if !errors.Is(err, ErrStale) {
			t.Fatalf("stale attach: %v", err)
		}
	case <-time.After(10 * time.Second):
		t.Fatal("stale attach kept running")
	}
	select {
	case err := <-newer:
		t.Fatalf("live attach ended: %v", err)
	case <-time.After(100 * time.Millisecond):
	}
	other := attachAs("b", 1)
	select {
	case err := <-newer:
		if !errors.Is(err, ErrSuperseded) {
			t.Fatalf("live attach: %v", err)
		}
	case <-time.After(10 * time.Second):
		t.Fatal("another client did not supersede")
	}
	_ = other
}

// Of two concurrent attaches exactly one is superseded; both streams stay dense from their start.
func TestAttachSupersedeRace(t *testing.T) {
	m := newManager(t, t.TempDir(), nil)
	s := spawn(t, m, sh("sup", proto.ModePTY, `while :; do echo x; sleep 0.005; done`))
	for round := range 50 {
		a, b := startAttach(t, s, 1), startAttach(t, s, 1)
		var loser, winner *run
		select {
		case err := <-a.fin:
			a.fin <- err
			loser, winner = a, b
		case err := <-b.fin:
			b.fin <- err
			loser, winner = b, a
		case <-time.After(10 * time.Second):
			t.Fatalf("round %d: nobody superseded", round)
		}
		lrecs, reason, err := loser.finish(t)
		if !errors.Is(err, ErrSuperseded) || reason != proto.DetachSuperseded {
			t.Fatalf("round %d: loser reason=%q err=%v", round, reason, err)
		}
		assertDense(t, lrecs, 1)
		deadline := time.Now().Add(10 * time.Second)
		for {
			if recs, _ := winner.snapshot(); len(recs) >= 3 {
				break
			}
			if time.Now().After(deadline) {
				t.Fatalf("round %d: winner starved", round)
			}
			time.Sleep(time.Millisecond)
		}
		select {
		case err := <-winner.fin:
			t.Fatalf("round %d: winner ended: %v", round, err)
		default:
		}
		winner.cancel()
		wrecs, reason, _ := winner.finish(t)
		if reason != "" {
			t.Fatalf("round %d: winner got detach %q", round, reason)
		}
		assertDense(t, wrecs, 1)
	}
}

type gateFS struct {
	journal.FS
	gate chan struct{}
}

type gateFile struct {
	journal.File
	gate chan struct{}
}

func (g gateFS) OpenFile(name string, flag int, perm fs.FileMode) (journal.File, error) {
	f, err := g.FS.OpenFile(name, flag, perm)
	return gateFile{f, g.gate}, err
}

func (f gateFile) Sync() error { <-f.gate; return f.File.Sync() }

// A client never gets a record before it is fsynced: after a daemon crash its seq could be reused.
func TestAttachDeliversDurableOnly(t *testing.T) {
	gate := make(chan struct{})
	var once sync.Once
	open := func() { once.Do(func() { close(gate) }) }
	m := newManager(t, t.TempDir(), func(c *Config) { c.Journal.FS = gateFS{FS: journal.OS, gate: gate} })
	t.Cleanup(open) // runs before the manager closes
	s := spawn(t, m, sh("dur", proto.ModePTY, `echo hello; sleep 30`))
	r := startAttach(t, s, 1)
	time.Sleep(300 * time.Millisecond)
	if recs, _ := r.snapshot(); len(recs) != 0 {
		t.Fatalf("%d records delivered before fsync", len(recs))
	}
	open()
	deadline := time.Now().Add(10 * time.Second)
	for !strings.Contains(func() string { recs, _ := r.snapshot(); return outputText(recs) }(), "hello") {
		if time.Now().After(deadline) {
			t.Fatal("output never delivered after fsync")
		}
		time.Sleep(5 * time.Millisecond)
	}
}

// Attaching from before retention gets the gap and only the repaint window of output, but every
// event, however old.
func TestAttachRetentionGapRepaint(t *testing.T) {
	m := newManager(t, t.TempDir(), func(c *Config) {
		c.Journal.SegmentSize, c.Journal.OutputRetain, c.TailBytes = 16<<10, 64<<10, 32<<10
	})
	s := spawn(t, m, sh("ret", proto.ModePTY, `sleep 0.3; head -c 600000 /dev/zero | tr '\0' x`))
	if _, err := s.AppendHook("t1", []byte(`{"n":1}`)); err != nil {
		t.Fatal(err)
	}
	<-s.Done()
	recs, reason, err := startAttach(t, s, 1).finish(t)
	if err != nil || reason != proto.DetachExited {
		t.Fatalf("reason=%q err=%v", reason, err)
	}
	var gap *journal.Gap
	var hooks, outBytes int
	var lastSeq uint64
	for _, r := range recs {
		if r.Seq <= lastSeq {
			t.Fatalf("seq %d after %d", r.Seq, lastSeq)
		}
		lastSeq = r.Seq
		switch journal.Kind(r.Kind) {
		case journal.KindGap:
			g, err := journal.DecodeGap(r.Payload)
			if err != nil || g.Reason != journal.GapRetention || gap != nil {
				t.Fatalf("gap %+v err %v", g, err)
			}
			gap = &g
		case journal.KindHook:
			hooks++
		case journal.KindOutput:
			if gap == nil || r.Seq <= gap.To {
				t.Fatalf("output seq %d not after gap %+v", r.Seq, gap)
			}
			outBytes += len(r.Payload)
		}
	}
	if gap == nil || hooks != 1 || outBytes == 0 || outBytes > 32<<10 {
		t.Fatalf("gap=%+v hooks=%d outBytes=%d", gap, hooks, outBytes)
	}
}

func TestSpawnIdempotentAndConflict(t *testing.T) {
	m := newManager(t, t.TempDir(), nil)
	spec := sh("idem", proto.ModePTY, `sleep 30`)
	var mu sync.Mutex
	created := 0
	var wg sync.WaitGroup
	for range 16 {
		wg.Go(func() {
			if _, c, err := m.Create(spec); err != nil {
				t.Error(err)
			} else if c {
				mu.Lock()
				created++
				mu.Unlock()
			}
		})
	}
	wg.Wait()
	if created != 1 || m.Live() != 1 {
		t.Fatalf("created %d, live %d", created, m.Live())
	}
	other := spec
	other.Argv = []string{"sh", "-c", "sleep 31"}
	if _, _, err := m.Create(other); !errors.Is(err, ErrSpecConflict) {
		t.Fatalf("different spec: %v", err)
	}
}

// A daemon that died with a running child leaves a journal without an exit: the next daemon kills
// the leftover group and closes the session with a lost exit.
func TestRestartEndsLeftoverSession(t *testing.T) {
	dirA := t.TempDir()
	a := newManager(t, dirA, nil)
	sa := spawn(t, a, sh("crash", proto.ModePTY, `sleep 60`))
	testx.WaitUntil(t, 10*time.Second, func() bool { // the child's pid is in meta: a crash now leaves a leftover
		mt, err := readMeta(filepath.Join(dirA, "journal", "crash"))
		return err == nil && mt.Pid != 0
	})
	dirB := t.TempDir()
	if err := filepath.WalkDir(dirA, func(p string, d fs.DirEntry, err error) error {
		if err != nil {
			return err
		}
		rel, _ := filepath.Rel(dirA, p)
		if d.IsDir() {
			return os.MkdirAll(filepath.Join(dirB, rel), 0o700)
		}
		b, err := os.ReadFile(p)
		if err != nil {
			return err
		}
		return os.WriteFile(filepath.Join(dirB, rel), b, 0o600)
	}); err != nil {
		t.Fatal(err)
	}
	b := newManager(t, dirB, nil)
	sb, ok := b.Session("crash")
	if !ok {
		t.Fatal("session not reopened")
	}
	info := sb.Info()
	if info.Running || info.Exit == nil || !info.Exit.Lost {
		t.Fatalf("info %+v", info)
	}
	select {
	case <-sa.Done():
	case <-time.After(10 * time.Second):
		t.Fatal("leftover child not killed")
	}
	recs, reason, err := startAttach(t, sb, 1).finish(t)
	if err != nil || reason != proto.DetachExited {
		t.Fatalf("reason=%q err=%v", reason, err)
	}
	var e proto.ExitPayload
	if last := recs[len(recs)-1]; journal.Kind(last.Kind) != journal.KindExit || proto.Decode(last.Payload, &e) != nil || !e.Lost {
		t.Fatalf("last record %+v", last)
	}
}

// A kill between journaling the exit and writing meta must not add a Lost exit behind the real one.
func TestRestartKeepsJournaledExit(t *testing.T) {
	t.Run("last record", func(t *testing.T) { restartKeepsExit(t, false) })
	// A corrupt tail in the other log: recovery marks it with a gap behind the exit.
	t.Run("gap behind it", func(t *testing.T) { restartKeepsExit(t, true) })
}

func restartKeepsExit(t *testing.T, corrupt bool) {
	t.Helper()
	dir := t.TempDir()
	a := newManager(t, dir, nil)
	sa := spawn(t, a, sh("done", proto.ModePTY, `echo hi; exit 3`))
	select {
	case <-sa.Done():
	case <-time.After(10 * time.Second):
		t.Fatal("child did not exit")
	}
	if err := a.Close(); err != nil {
		t.Fatal(err)
	}
	if err := writeMeta(filepath.Join(dir, "journal", "done"), func(m *meta) { m.Exited, m.Exit = false, nil }); err != nil {
		t.Fatal(err)
	}
	if corrupt {
		segs, err := filepath.Glob(filepath.Join(dir, "journal", "done", "output", "*.seg"))
		if err != nil || len(segs) == 0 {
			t.Fatalf("output segments %v, %v", segs, err)
		}
		f, err := os.OpenFile(segs[len(segs)-1], os.O_APPEND|os.O_WRONLY, 0)
		if err != nil {
			t.Fatal(err)
		}
		// A zero length is a bad record that is not at the end, so not a torn tail.
		_, werr := f.Write(make([]byte, 16))
		if err := errors.Join(werr, f.Close()); err != nil {
			t.Fatal(err)
		}
	}
	b := newManager(t, dir, nil)
	sb, ok := b.Session("done")
	if !ok {
		t.Fatal("session not reopened")
	}
	if info := sb.Info(); info.Exit == nil || info.Exit.Lost || info.Exit.Code != 3 {
		t.Fatalf("info %+v", info)
	}
	recs, _, err := startAttach(t, sb, 1).finish(t)
	if err != nil {
		t.Fatal(err)
	}
	exits := 0
	for _, r := range recs {
		if journal.Kind(r.Kind) == journal.KindExit {
			exits++
		}
	}
	last := journal.KindExit
	if corrupt {
		last = journal.KindGap
	}
	if exits != 1 || journal.Kind(recs[len(recs)-1].Kind) != last {
		t.Fatalf("%d exit records, last %+v", exits, recs[len(recs)-1])
	}
}

// Input and resize reach the PTY, a resize is journaled, Ack is kept, and only an exited session
// can be removed.
func TestInputResizeAckRemove(t *testing.T) {
	dir := t.TempDir()
	m := newManager(t, dir, nil)
	s := spawn(t, m, sh("io", proto.ModePTY, `read x; stty size; echo got:$x`))
	if err := s.Resize(100, 30); err != nil {
		t.Fatal(err)
	}
	if err := s.Write([]byte("hi\n")); err != nil {
		t.Fatal(err)
	}
	if err := m.Remove(s.ID()); !errors.Is(err, ErrRunning) {
		t.Fatalf("remove running: %v", err)
	}
	recs, _, err := startAttach(t, s, 1).finish(t)
	if err != nil {
		t.Fatal(err)
	}
	if out := outputText(recs); !strings.Contains(out, "30 100\n") || !strings.Contains(out, "got:hi\n") {
		t.Fatalf("output %q", out)
	}
	resized := false
	for _, r := range recs {
		var mp proto.MetaPayload
		if journal.Kind(r.Kind) == journal.KindMeta && proto.Decode(r.Payload, &mp) == nil && mp.Op == proto.MetaResize {
			resized = mp.Cols == 100 && mp.Rows == 30
		}
	}
	s.Ack(recs[len(recs)-1].Seq)
	if !resized || s.Info().Acked != recs[len(recs)-1].Seq {
		t.Fatalf("resized=%v info=%+v", resized, s.Info())
	}
	<-s.Done()
	if err := s.Write([]byte("x")); !errors.Is(err, ErrExited) {
		t.Fatalf("write after exit: %v", err)
	}
	if err := m.Remove("io"); err != nil {
		t.Fatal(err)
	}
	if _, err := os.Stat(filepath.Join(dir, "journal", "io")); !errors.Is(err, fs.ErrNotExist) {
		t.Fatalf("journal dir after remove: %v", err)
	}
}

type fullFS struct {
	journal.FS
	full *atomic.Bool
	hits *atomic.Int64 // writes refused for lack of space; may be nil
}

type fullFile struct {
	journal.File
	full *atomic.Bool
	hits *atomic.Int64
}

func (f fullFS) OpenFile(name string, flag int, perm fs.FileMode) (journal.File, error) {
	h, err := f.FS.OpenFile(name, flag, perm)
	return fullFile{h, f.full, f.hits}, err
}

func (f fullFile) Write(b []byte) (int, error) {
	if f.full.Load() {
		if f.hits != nil {
			f.hits.Add(1)
		}
		return 0, &fs.PathError{Op: "write", Path: "journal", Err: syscall.ENOSPC}
	}
	return f.File.Write(b)
}

// A spawn stuck on a full disk must not freeze lookups, listing or Close.
func TestCreateOnFullDiskKeepsManagerResponsive(t *testing.T) {
	var full atomic.Bool
	var hits atomic.Int64
	m := newManager(t, t.TempDir(), func(c *Config) { c.Journal.FS = fullFS{FS: journal.OS, full: &full, hits: &hits} })
	full.Store(true)
	spec := sh("stuck", proto.ModePTY, `sleep 30`)
	res := make(chan error, 2)
	go func() { _, _, err := m.Create(spec); res <- err }()
	testx.WaitUntil(t, 10*time.Second, func() bool { return hits.Load() > 0 }) // the spawn is stuck on the disk
	done := make(chan struct{})
	go func() {
		m.List()
		m.Session("stuck")
		go func() { _, _, err := m.Create(spec); res <- err }() // a duplicate waits for the first
		close(done)
	}()
	select {
	case <-done:
	case <-time.After(5 * time.Second):
		t.Fatal("lookup blocked behind a stuck spawn")
	}
	closed := make(chan error, 1)
	go func() { closed <- m.Close() }()
	select {
	case <-closed:
	case <-time.After(10 * time.Second):
		t.Fatal("Close blocked behind a stuck spawn")
	}
	for range 2 {
		select {
		case err := <-res:
			if err == nil {
				t.Fatal("spawn on a full disk succeeded")
			}
		case <-time.After(10 * time.Second):
			t.Fatal("Create never returned after Close")
		}
	}
}

// A live session whose output waits on a full disk must not keep Close from returning.
func TestCloseWithLiveSessionOnFullDisk(t *testing.T) {
	var full atomic.Bool
	m := newManager(t, t.TempDir(), func(c *Config) { c.Journal.FS = fullFS{FS: journal.OS, full: &full} })
	s := spawn(t, m, sh("live", proto.ModePTY, `while :; do echo line; sleep 0.05; done`))
	full.Store(true)
	deadline := time.Now().Add(5 * time.Second)
	for s.Info().LastSeq < 2 && time.Now().Before(deadline) {
		time.Sleep(20 * time.Millisecond)
	}
	time.Sleep(500 * time.Millisecond) // the pump is inside a blocked append
	closed := make(chan error, 1)
	go func() { closed <- m.Close() }()
	select {
	case <-closed:
	case <-time.After(15 * time.Second):
		t.Fatal("Close blocked behind a session stuck on a full disk")
	}
}

// A child that stops reading stdin must not block the caller: queued input fails fast once the
// queue is full.
func TestQueueInputNeverBlocksOnStalledChild(t *testing.T) {
	m := newManager(t, t.TempDir(), nil)
	s := spawn(t, m, sh("stall", proto.ModePipe, `sleep 30`))
	chunk := bytes.Repeat([]byte("x"), 1<<20)
	res := make(chan error, 1)
	go func() {
		for range inputQueueLen + 8 {
			if err := s.QueueInput(chunk, false); err != nil {
				res <- err
				return
			}
		}
		res <- nil
	}()
	select {
	case err := <-res:
		if !errors.Is(err, ErrInputBacklog) {
			t.Fatalf("got %v, want ErrInputBacklog", err)
		}
	case <-time.After(10 * time.Second):
		t.Fatal("QueueInput blocked on a child that does not read")
	}
}

// Helpers a session runs (kira-git, pack-bridge) find the daemon through its own state dir.
func TestChildGetsDaemonStateDir(t *testing.T) {
	dir := t.TempDir()
	m := newManager(t, dir, nil)
	s := spawn(t, m, sh("env", proto.ModePTY, `echo state=$KIRA_RUNNER_STATE`))
	r := startAttach(t, s, 1)
	recs, _, err := r.finish(t)
	if err != nil || !strings.Contains(outputText(recs), "state="+dir+"\n") {
		t.Fatalf("output %q err %v", outputText(recs), err)
	}
}

// A hook that queued for the journal behind a writer stuck on a full disk lands before the exit
// record that writer's later records lead to: the shim gets 200, never 410.
func TestHookQueuedOnFullDiskLandsBeforeExit(t *testing.T) {
	// One P: the woken hook waiter cannot run until the writer yields, so an unfair lock lets the
	// writer take it again and again.
	prev := runtime.GOMAXPROCS(1)
	t.Cleanup(func() { runtime.GOMAXPROCS(prev) })
	var full atomic.Bool
	m := newManager(t, t.TempDir(), func(c *Config) {
		c.Journal.FS = fullFS{FS: journal.OS, full: &full}
		c.Journal.RetryInitial, c.Journal.RetryMax = 2*time.Millisecond, 10*time.Millisecond
	})
	s := spawn(t, m, sh("h", proto.ModePipe, `sleep 30`))
	full.Store(true)
	writer := make(chan struct{})
	go func() { // a pump that writes on at once, then the exit record
		defer close(writer)
		for range 2000 {
			if _, err := s.record(journal.KindOutput, []byte("line")); err != nil {
				return
			}
		}
		_, _ = s.record(journal.KindExit, []byte("{}"))
	}()
	deadline := time.Now().Add(10 * time.Second)
	for !s.Info().Paused && time.Now().Before(deadline) {
		time.Sleep(10 * time.Millisecond)
	}
	res := make(chan error, 1)
	go func() { _, err := s.AppendHook("h", []byte(`{}`)); res <- err }()
	testx.WaitBlocked(t, 10*time.Second, "chan send", "(*Session).appendHookWith", 1) // queued behind the blocked append
	full.Store(false)
	select {
	case err := <-res:
		if err != nil {
			t.Fatalf("queued hook: %v", err)
		}
	case <-time.After(10 * time.Second):
		t.Fatal("hook never answered")
	}
	<-writer
}

// stallFS makes every fsync of a segment take stall, as a busy disk does. Appends wait behind it.
type stallFS struct {
	journal.FS
	stall time.Duration
}

func (f stallFS) OpenFile(name string, flag int, perm fs.FileMode) (journal.File, error) {
	file, err := f.FS.OpenFile(name, flag, perm)
	if err != nil {
		return nil, err
	}
	return stallFile{file, f.stall}, nil
}

type stallFile struct {
	journal.File
	stall time.Duration
}

func (f stallFile) Sync() error {
	time.Sleep(f.stall)
	return f.File.Sync()
}

// DrainGrace bounds the wait for a holder of the child's output, never the journaling of output
// the child already wrote: a disk slower than the grace must not cut the tail.
func TestSlowJournalKeepsOutputOfExitedChild(t *testing.T) {
	const script = `echo one; sleep 0.05; echo two; sleep 0.05; echo three`
	for _, mode := range []string{proto.ModePipe, proto.ModePTY} {
		t.Run(mode, func(t *testing.T) {
			m := newManager(t, t.TempDir(), func(c *Config) {
				c.DrainGrace = 100 * time.Millisecond
				c.Journal.FS = stallFS{journal.OS, 500 * time.Millisecond}
			})
			recs, reason, err := startAttach(t, spawn(t, m, sh("slow", mode, script)), 1).finish(t)
			if err != nil || reason != proto.DetachExited {
				t.Fatalf("attach: reason=%q err=%v", reason, err)
			}
			assertDense(t, recs, 1)
			got := outputText(recs)
			for _, r := range recs {
				if journal.Kind(r.Kind) == journal.KindLine {
					var p proto.LinePayload
					if err := proto.Decode(r.Payload, &p); err != nil {
						t.Fatal(err)
					}
					got += string(p.Text) + "\n"
				}
			}
			if got != "one\ntwo\nthree\n" {
				t.Fatalf("output %q", got)
			}
		})
	}
}

// holderEnv makes the test binary start a holder instead of running tests; it names the file that
// gets the holder's pid.
const holderEnv = "KIRA_TEST_HOLDER"

func TestMain(m *testing.M) {
	if pidFile := os.Getenv(holderEnv); pidFile != "" {
		if err := startHolder(pidFile, os.Args[1:]); err != nil {
			fmt.Fprintln(os.Stderr, err)
			os.Exit(1)
		}
		os.Exit(0)
	}
	os.Exit(m.Run())
}

// startHolder leaves argv running in a session of its own with this process's stdout. It has left
// the group by the time Start returns, so neither a group kill nor a terminal hangup reaches it.
func startHolder(pidFile string, argv []string) error {
	cmd := exec.Command(argv[0], argv[1:]...)
	cmd.Stdout = os.Stdout
	cmd.SysProcAttr = &syscall.SysProcAttr{Setsid: true}
	if err := cmd.Start(); err != nil {
		return err
	}
	return os.WriteFile(pidFile, []byte(strconv.Itoa(cmd.Process.Pid)), 0o600)
}

// A process that keeps the output open after the child exited never pins the session: one in the
// child's group, one that left it and stays silent, and one that left it and keeps writing.
func TestOutputHolderDoesNotPinExitedChild(t *testing.T) {
	self, err := os.Executable()
	if err != nil {
		t.Fatal(err)
	}
	// $0 is the pid file, $1 the test binary.
	cases := []struct {
		name, script string
		survives     bool // the holder outlives the session
	}{
		{"group", `sleep 30 & echo done`, false},
		{"escaped-silent", holderEnv + `="$0" "$1" sleep 30 && echo done`, true},
		{"escaped-writing", `echo done; ` + holderEnv + `="$0" "$1" yes && sleep 0.05`, false},
	}
	for _, mode := range []string{proto.ModePipe, proto.ModePTY} {
		for _, c := range cases {
			t.Run(mode+"/"+c.name, func(t *testing.T) {
				pidFile := filepath.Join(t.TempDir(), "pid")
				holder := func() int {
					b, err := os.ReadFile(pidFile)
					if err != nil {
						return 0
					}
					pid, _ := strconv.Atoi(string(b))
					return pid
				}
				t.Cleanup(func() {
					if pid := holder(); pid > 0 {
						_ = syscall.Kill(pid, syscall.SIGKILL)
					}
				})
				m := newManager(t, t.TempDir(), func(cfg *Config) { cfg.DrainGrace = 100 * time.Millisecond })
				spec := sh("hold", mode, c.script)
				spec.Argv = append(spec.Argv, pidFile, self)
				s := spawn(t, m, spec)
				select {
				case <-s.Done():
				case <-time.After(30 * time.Second):
					t.Fatal("session never ended")
				}
				if code := s.Info().Exit.Code; code != 0 {
					t.Fatalf("exit code %d: the holder did not start", code)
				}
				if c.survives && (holder() <= 0 || syscall.Kill(holder(), 0) != nil) {
					t.Fatal("the holder did not outlive the session, so nothing held the output")
				}
			})
		}
	}
}
