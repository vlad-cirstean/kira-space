package hosts_test

import (
	"context"
	"errors"
	"fmt"
	"io"
	"log/slog"
	"os"
	"slices"
	"sync"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/hosts"
	"github.com/kirathecat/kira-studio/internal/runner/client"
	"github.com/kirathecat/kira-studio/internal/runner/daemon"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
	"github.com/kirathecat/kira-studio/internal/runner/runnertest"
	"github.com/kirathecat/kira-studio/internal/runner/transport"
)

// standIn is a Backend whose "container" is a local runner reached over ProcStdio, the same link
// Docker gives: stopping it makes dials fail and cuts the open links.
type standIn struct {
	t     *testing.T
	proc  *runnertest.Proc
	mu    sync.Mutex
	st    hosts.ContainerStatus
	ref   string // image the next Build returns
	down  bool   // container stopped: dials fail
	engDn bool   // engine unreachable
	mute  bool   // the container runs but its runner never answers
	links []io.Closer
	rms   int
	// olders are the daemons of other runner versions in the container, by version.
	olders map[string]*runnertest.Proc
}

func (b *standIn) Build(_ context.Context, _ hosts.Host, log io.Writer) (string, error) {
	fmt.Fprintf(log, "built %s\n", b.ref)
	return b.ref, nil
}

func (b *standIn) Status(context.Context, hosts.Host) (hosts.ContainerStatus, error) {
	b.mu.Lock()
	defer b.mu.Unlock()
	return b.st, nil
}

func (b *standIn) Start(_ context.Context, _ hosts.Host, image string) (transport.Transport, error) {
	b.mu.Lock()
	defer b.mu.Unlock()
	if b.engDn {
		return nil, fmt.Errorf("%w: no socket", hosts.ErrEngineDown)
	}
	if !b.st.Exists {
		b.st.Image = image
	}
	b.st.Exists, b.st.Running, b.down = true, true, false
	self, err := os.Executable()
	if err != nil {
		return nil, err
	}
	return gate{b, transport.ProcStdio{Argv: []string{self, "--stdio", "--state", b.proc.State}, Tag: "docker:test"}}, nil
}

// LiveVersions lists the versions of b.olders that hold a session, as `kira-runner list` does in a
// container; Reach dials one.
func (b *standIn) LiveVersions(ctx context.Context, _ hosts.Host) ([]string, error) {
	b.mu.Lock()
	defer b.mu.Unlock()
	var out []string
	for v, p := range b.olders {
		c, err := client.Dial(ctx, transport.UnixSocket{Path: daemon.SockPath(p.State)}, client.Options{KiraVersion: "test"})
		if err != nil {
			return nil, err
		}
		list, err := c.List(ctx)
		_ = c.Close()
		if err != nil {
			return nil, err
		}
		if slices.ContainsFunc(list, func(s proto.SessionInfo) bool { return s.Running }) {
			out = append(out, v)
		}
	}
	return out, nil
}

func (b *standIn) Reach(_ hosts.Host, ver string) transport.Transport {
	b.mu.Lock()
	defer b.mu.Unlock()
	self, _ := os.Executable()
	return gate{b, transport.ProcStdio{Argv: []string{self, "--stdio", "--state", b.olders[ver].State}, Tag: "docker:test"}}
}

func (b *standIn) Stop(context.Context, hosts.Host) error {
	b.cut(true)
	b.mu.Lock()
	b.st.Running = false
	b.mu.Unlock()
	return nil
}

func (b *standIn) Remove(context.Context, hosts.Host, bool) error {
	b.cut(true)
	b.mu.Lock()
	b.st, b.rms = hosts.ContainerStatus{}, b.rms+1
	b.mu.Unlock()
	return nil
}

// cut closes every open link; down also refuses new ones.
func (b *standIn) cut(down bool) {
	b.mu.Lock()
	links := b.links
	b.links, b.down = nil, down
	b.mu.Unlock()
	for _, l := range links {
		_ = l.Close()
	}
}

func (b *standIn) up() {
	b.mu.Lock()
	b.down = false
	b.mu.Unlock()
}

type gate struct {
	b     *standIn
	inner transport.Transport
}

func (g gate) Name() string { return g.inner.Name() }
func (g gate) Dial(ctx context.Context) (transport.Link, error) {
	g.b.mu.Lock()
	down := g.b.down || g.b.mute
	g.b.mu.Unlock()
	if down {
		return nil, errors.New("container is not running")
	}
	l, err := g.inner.Dial(ctx)
	if err == nil {
		g.b.mu.Lock()
		g.b.links = append(g.b.links, l)
		g.b.mu.Unlock()
	}
	return l, err
}

type fixedHosts struct{}

func (fixedHosts) Get(id string) (hosts.Host, error) { return hosts.Host{ID: id, Name: id}, nil }

func newManager(t *testing.T) (*hosts.Manager, *standIn, *states) {
	t.Helper()
	b := &standIn{t: t, proc: runnertest.StartProc(t), ref: "img:1"}
	seen := &states{}
	m := &hosts.Manager{
		Hosts: fixedHosts{}, Backend: b, Seqs: &runnertest.MemStore{}, KiraVersion: "test",
		Tune: func(c *client.Config) {
			c.OfflineAfter, c.Backoff = 2, runnertest.ConstantGap(5*time.Millisecond)
			c.Log = slog.New(slog.DiscardHandler)
		},
	}
	m.SetOnChange(func(_ string, i hosts.Info) { seen.add(i.State) })
	t.Cleanup(m.Close)
	return m, b, seen
}

type states struct {
	mu  sync.Mutex
	got []hosts.State
}

func (s *states) add(st hosts.State) {
	s.mu.Lock()
	defer s.mu.Unlock()
	if len(s.got) == 0 || s.got[len(s.got)-1] != st {
		s.got = append(s.got, st)
	}
}

func (s *states) all() []hosts.State {
	s.mu.Lock()
	defer s.mu.Unlock()
	return slices.Clone(s.got)
}

func waitState(t *testing.T, m *hosts.Manager, want hosts.State) {
	t.Helper()
	runnertest.WaitFor(t, 20*time.Second, "host state "+string(want), func() bool { return m.Info("h1").State == want })
}

// Lifecycle: build, start (the runner answers), a live session refuses recreate and remove, a new
// image marks recreate pending, recreate after the session ends keeps the host connected.
func TestManagerLifecycle(t *testing.T) {
	m, b, seen := newManager(t)
	ctx := context.Background()
	if _, err := m.Build(ctx, "h1"); err != nil || m.BuildLog("h1") != "built img:1\n" {
		t.Fatalf("Build: %v, log %q", err, m.BuildLog("h1"))
	}
	if _, err := m.Start(ctx, "h1"); err != nil {
		t.Fatal(err)
	}
	cl, err := m.Client(ctx, "h1")
	if err != nil {
		t.Fatal(err)
	}
	if _, err := cl.Start(ctx, runnertest.PipeSpec("s1", "sleep 3")); err != nil {
		t.Fatal(err)
	}
	if _, err := m.Recreate(ctx, "h1"); !errors.Is(err, hosts.ErrSessionsLive) {
		t.Fatalf("Recreate with a live session = %v", err)
	}
	if err := m.Remove(ctx, "h1"); !errors.Is(err, hosts.ErrSessionsLive) {
		t.Fatalf("Remove with a live session = %v", err)
	}
	b.ref = "img:2"
	if info, err := m.Build(ctx, "h1"); err != nil || !info.RecreatePending || info.State != hosts.StateConnected {
		t.Fatalf("Build over a running container = %+v, %v", info, err)
	}
	runnertest.WaitFor(t, 10*time.Second, "session to end", func() bool {
		list, err := cl.List(ctx)
		return err == nil && len(list) == 1 && !list[0].Running
	})
	info, err := m.Recreate(ctx, "h1")
	if err != nil || info.State != hosts.StateConnected || info.RecreatePending || b.rms != 1 {
		t.Fatalf("Recreate = %+v, %v, removes %d", info, err, b.rms)
	}
	if info, err := m.Stop(ctx, "h1"); err != nil || info.State != hosts.StateStopped {
		t.Fatalf("Stop = %+v, %v", info, err)
	}
	for _, want := range []hosts.State{hosts.StateBuilding, hosts.StateStarting, hosts.StateConnected, hosts.StateStopped} {
		if !slices.Contains(seen.all(), want) {
			t.Errorf("never saw state %s in %v", want, seen.all())
		}
	}
}

// A container that stops mid-session takes the host offline; when it is back the same client
// reconnects. An unreachable engine is offline too, not an error.
func TestManagerOfflineThenReconnect(t *testing.T) {
	m, b, _ := newManager(t)
	ctx := context.Background()
	if _, err := m.Start(ctx, "h1"); err != nil {
		t.Fatal(err)
	}
	b.cut(true)
	waitState(t, m, hosts.StateOffline)
	b.up()
	waitState(t, m, hosts.StateConnected)

	if _, err := m.Stop(ctx, "h1"); err != nil {
		t.Fatal(err)
	}
	b.engDn = true
	if info, err := m.Start(ctx, "h1"); !errors.Is(err, hosts.ErrEngineDown) || info.State != hosts.StateOffline {
		t.Fatalf("Start with the engine down = %+v, %v", info, err)
	}
}

// After a desktop restart the manager has no link yet; Recreate and Remove must reconnect and
// see the live agent instead of assuming idle.
func TestManagerRecreateAfterRestartSeesLiveSession(t *testing.T) {
	m1, b, _ := newManager(t)
	ctx := context.Background()
	if _, err := m1.Start(ctx, "h1"); err != nil {
		t.Fatal(err)
	}
	cl, err := m1.Client(ctx, "h1")
	if err != nil {
		t.Fatal(err)
	}
	if _, err := cl.Start(ctx, runnertest.PipeSpec("s1", "sleep 30")); err != nil {
		t.Fatal(err)
	}
	m1.Close()
	m2 := &hosts.Manager{
		Hosts: fixedHosts{}, Backend: b, Seqs: &runnertest.MemStore{}, KiraVersion: "test",
		Tune: func(c *client.Config) {
			c.OfflineAfter, c.Backoff = 2, runnertest.ConstantGap(5*time.Millisecond)
			c.Log = slog.New(slog.DiscardHandler)
		},
	}
	t.Cleanup(m2.Close)
	if _, err := m2.Recreate(ctx, "h1"); !errors.Is(err, hosts.ErrSessionsLive) || b.rms != 0 {
		t.Fatalf("Recreate after restart = %v, removes %d", err, b.rms)
	}
	if err := m2.Remove(ctx, "h1"); !errors.Is(err, hosts.ErrSessionsLive) || b.rms != 0 {
		t.Fatalf("Remove after restart = %v, removes %d", err, b.rms)
	}
}

// A container keeps the daemon of an earlier runner version side by side with the current one.
// Its agent must refuse Recreate and Remove and stay reachable through Older.
func TestManagerSeesSessionOfEarlierRunnerVersion(t *testing.T) {
	m, b, _ := newManager(t)
	ctx := context.Background()
	if _, err := m.Start(ctx, "h1"); err != nil {
		t.Fatal(err)
	}
	old := runnertest.StartProc(t)
	b.olders = map[string]*runnertest.Proc{"v-old": old}
	oc, err := client.Dial(ctx, old.Transport(), client.Options{KiraVersion: "test"})
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = oc.Close() })
	if _, err := oc.Start(ctx, runnertest.PipeSpec("s-old", "sleep 30")); err != nil {
		t.Fatal(err)
	}
	if _, err := m.Recreate(ctx, "h1"); !errors.Is(err, hosts.ErrSessionsLive) || b.rms != 0 {
		t.Fatalf("Recreate with an earlier version's session = %v, removes %d", err, b.rms)
	}
	if err := m.Remove(ctx, "h1"); !errors.Is(err, hosts.ErrSessionsLive) || b.rms != 0 {
		t.Fatalf("Remove with an earlier version's session = %v, removes %d", err, b.rms)
	}
	if vs, err := m.LiveVersions(ctx, "h1"); err != nil || !slices.Equal(vs, []string{"v-old"}) {
		t.Fatalf("LiveVersions = %v, %v", vs, err)
	}
	cl, err := m.Older(ctx, "h1", "v-old")
	if err != nil {
		t.Fatal(err)
	}
	list, err := cl.List(ctx)
	if err != nil || len(list) != 1 || list[0].Session != "s-old" {
		t.Fatalf("older link lists %+v, %v", list, err)
	}
	if _, err := m.Older(ctx, "h1", "v-none"); !errors.Is(err, hosts.ErrNoDaemon) {
		t.Fatalf("Older of a version without sessions = %v", err)
	}
}

// A running container whose runner does not answer refuses Recreate and Remove with a named
// error, and the link the check opened is closed again.
func TestManagerRecreateWithSilentRunner(t *testing.T) {
	m1, b, _ := newManager(t)
	if _, err := m1.Start(context.Background(), "h1"); err != nil {
		t.Fatal(err)
	}
	m1.Close()
	m2 := &hosts.Manager{
		Hosts: fixedHosts{}, Backend: b, Seqs: &runnertest.MemStore{}, KiraVersion: "test",
		Tune: func(c *client.Config) { c.Log = slog.New(slog.DiscardHandler) },
	}
	t.Cleanup(m2.Close)
	b.mu.Lock()
	b.mute = true
	b.mu.Unlock()
	ctx, cancel := context.WithTimeout(context.Background(), 300*time.Millisecond)
	defer cancel()
	if _, err := m2.Recreate(ctx, "h1"); !errors.Is(err, hosts.ErrRunnerSilent) || b.rms != 0 {
		t.Fatalf("Recreate with a silent runner = %v, removes %d", err, b.rms)
	}
	if _, err := m2.Existing("h1"); !errors.Is(err, hosts.ErrNotStarted) {
		t.Fatalf("the check left its link open: %v", err)
	}
}
