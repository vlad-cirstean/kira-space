package runnertest

import (
	"bytes"
	"context"
	"encoding/json"
	"fmt"
	"net"
	"net/http"
	"os"
	"path/filepath"
	"sync"
	"syscall"
	"testing"
	"time"

	"github.com/cenkalti/backoff/v5"
	"github.com/kirathecat/kira-studio/internal/loginshell"
	"github.com/kirathecat/kira-studio/internal/runner/client"
	"github.com/kirathecat/kira-studio/internal/runner/daemon"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
	"github.com/kirathecat/kira-studio/internal/runner/transport"
	"github.com/shirou/gopsutil/v4/process"
	"go.uber.org/goleak"
)

// MemStore is a client.SeqStore in memory. It never moves a seq back, like the real table.
type MemStore struct {
	mu   sync.Mutex
	seqs map[string]uint64
}

func (m *MemStore) LastSeq(id string) (uint64, error) {
	m.mu.Lock()
	defer m.mu.Unlock()
	return m.seqs[id], nil
}

func (m *MemStore) SetLastSeq(id string, seq uint64) error {
	m.mu.Lock()
	defer m.mu.Unlock()
	if m.seqs == nil {
		m.seqs = map[string]uint64{}
	}
	m.seqs[id] = max(m.seqs[id], seq)
	return nil
}

// WaitFor polls ok until it holds or timeout passes.
func WaitFor(t testing.TB, timeout time.Duration, what string, ok func() bool) {
	t.Helper()
	deadline := time.Now().Add(timeout)
	for !ok() {
		if time.Now().After(deadline) {
			t.Fatalf("timed out after %s waiting for %s", timeout, what)
		}
		time.Sleep(2 * time.Millisecond)
	}
}

// Leaks fails the test at cleanup when it left a goroutine running that was not running when
// Leaks was called. Call it first in a test: cleanups run last in, first out, so this one runs
// after every other cleanup.
func Leaks(t testing.TB) {
	t.Helper()
	opt := goleak.IgnoreCurrent()
	t.Cleanup(func() {
		if t.Failed() {
			return
		}
		if err := goleak.Find(opt); err != nil {
			t.Errorf("goroutine leak: %v", err)
		}
	})
}

// InProcess starts a daemon inside the test process. mut may adjust its config. It is closed at
// cleanup.
func InProcess(t testing.TB, state string, mut func(*daemon.ServerConfig)) *daemon.Server {
	t.Helper()
	cfg := daemon.ServerConfig{State: state, Version: "chaos", Sessions: daemon.Config{DrainGrace: 300 * time.Millisecond}, UserEnv: loginshell.NewUserEnv(loginshell.UserEnvOptions{})}
	if mut != nil {
		mut(&cfg)
	}
	s, err := daemon.Start(cfg)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = s.Close() })
	return s
}

// NewClient starts a Client with a 5 ms constant redial backoff. mut may adjust its config.
func NewClient(t testing.TB, tr transport.Transport, store client.SeqStore, mut func(*client.Config)) *client.Client {
	t.Helper()
	cfg := client.Config{
		Transport: tr, Store: store, Options: client.Options{KiraVersion: "chaos"}, OfflineAfter: 2,
		Backoff: ConstantGap(5 * time.Millisecond),
	}
	if mut != nil {
		mut(&cfg)
	}
	c := client.New(cfg)
	t.Cleanup(c.Close)
	return c
}

// Unix is the transport to the daemon in state.
func Unix(state string) transport.Transport {
	return transport.UnixSocket{Path: daemon.SockPath(state)}
}

// PipeSpec is a pipe session running script under sh.
func PipeSpec(id, script string) proto.SpawnSpec {
	return proto.SpawnSpec{Session: id, Mode: proto.ModePipe, Argv: []string{"sh", "-c", script}}
}

// Hooks posts hook events to a daemon's hook endpoint and remembers which the daemon acknowledged.
type Hooks struct {
	client *http.Client
	token  func(session string) string

	mu    sync.Mutex
	acked map[string][]string
}

// NewHooks reaches the hook socket sock; token gives the bearer for a session's hooks. Close drops
// its idle connections.
func NewHooks(sock string, token func(session string) string) *Hooks {
	tr := &http.Transport{
		DialContext: func(ctx context.Context, _, _ string) (net.Conn, error) {
			var d net.Dialer
			return d.DialContext(ctx, "unix", sock)
		},
		DisableKeepAlives: true,
	}
	return &Hooks{client: &http.Client{Transport: tr, Timeout: 20 * time.Second}, token: token, acked: map[string][]string{}}
}

// Post sends one non-decision hook for session. A 200 answer means the daemon made it durable, so
// the body must reach the desktop exactly once: Acked remembers it.
func (h *Hooks) Post(session, body string) error {
	req, err := http.NewRequest(http.MethodPost, "http://runner/hook", bytes.NewReader([]byte(body)))
	if err != nil {
		return err
	}
	req.Header.Set("Authorization", "Bearer "+h.token(session))
	req.Header.Set(daemon.HeaderTerminal, session)
	resp, err := h.client.Do(req)
	if err != nil {
		return err
	}
	_ = resp.Body.Close()
	if resp.StatusCode != http.StatusOK {
		return fmt.Errorf("hook answered %d", resp.StatusCode)
	}
	h.mu.Lock()
	h.acked[session] = append(h.acked[session], body)
	h.mu.Unlock()
	return nil
}

// HookBody is a hook body unique per session and index.
func HookBody(session string, i int) string {
	return fmt.Sprintf(`{"hook_event_name":"Notification","session_id":%q,"message":"n%d"}`, session, i)
}

// Acked is the bodies the daemon answered 200 for session, in post order.
func (h *Hooks) Acked(session string) []string {
	h.mu.Lock()
	defer h.mu.Unlock()
	return append([]string(nil), h.acked[session]...)
}

// Close drops idle connections.
func (h *Hooks) Close() { h.client.CloseIdleConnections() }

// Proc is a daemon running as its own process: the test binary re-executed as `kira-runner
// daemon` (see Main) and started by the real client.Launcher, so a kill -9 and the restart on the
// next dial are the production path.
type Proc struct {
	State    string
	Launcher *client.Launcher
}

// StartProc prepares a process daemon. It starts on the first dial of Transport. At cleanup the
// daemon is stopped and every agent group it left is killed.
func StartProc(t testing.TB) *Proc {
	t.Helper()
	self, err := os.Executable()
	if err != nil {
		t.Fatal(err)
	}
	l := &client.Launcher{Home: t.TempDir(), Version: "chaos", Source: self, Options: client.Options{KiraVersion: "chaos"}}
	p := &Proc{State: l.Dir("chaos"), Launcher: l}
	t.Cleanup(func() {
		pgids := p.Pgids()
		if pid, err := p.Pid(); err == nil {
			_ = syscall.Kill(pid, syscall.SIGTERM)
		}
		deadline := time.Now().Add(10 * time.Second)
		for !daemon.LockFree(p.State) && time.Now().Before(deadline) {
			time.Sleep(10 * time.Millisecond)
		}
		for _, g := range pgids {
			_ = syscall.Kill(-g, syscall.SIGKILL)
		}
	})
	return p
}

// Transport dials the daemon, starting it when none runs.
func (p *Proc) Transport() transport.Transport { return p.Launcher.Transport() }

// Pid is the daemon's pid from state.json.
func (p *Proc) Pid() (int, error) {
	b, err := os.ReadFile(filepath.Join(p.State, daemon.StateFile))
	if err != nil {
		return 0, err
	}
	var doc struct{ Pid int }
	if err := json.Unmarshal(b, &doc); err != nil || doc.Pid <= 0 {
		return 0, fmt.Errorf("state.json has no pid: %v", err)
	}
	return doc.Pid, nil
}

// Kill is kill -9 of the daemon. It waits until the lock is free.
func (p *Proc) Kill(t testing.TB) {
	t.Helper()
	pid, err := p.Pid()
	if err != nil {
		t.Fatal(err)
	}
	if err := syscall.Kill(pid, syscall.SIGKILL); err != nil {
		t.Fatal(err)
	}
	WaitFor(t, 10*time.Second, "killed daemon to release its lock", func() bool { return daemon.LockFree(p.State) })
}

// Hooks reaches the hook endpoint through the daemon's state file. A session's bearer is fetched
// per post; a daemon that does not answer yields an empty bearer, so the post fails unacked.
func (p *Proc) Hooks(t testing.TB, conn *client.Client) *Hooks {
	t.Helper()
	ctx, cancel := context.WithTimeout(context.Background(), 10*time.Second)
	defer cancel()
	env, err := conn.HookEnv(ctx, "probe")
	if err != nil {
		t.Fatal(err)
	}
	h := NewHooks(env.Socket, func(session string) string {
		tctx, tcancel := context.WithTimeout(context.Background(), 10*time.Second)
		defer tcancel()
		e, err := conn.HookEnv(tctx, session)
		if err != nil {
			return ""
		}
		return e.Token
	})
	t.Cleanup(h.Close)
	return h
}

// ChildPgid is the process group of a session's agent, from its session.json: 0 when none.
func ChildPgid(state, session string) int {
	b, err := os.ReadFile(filepath.Join(state, "journal", session, "session.json"))
	if err != nil {
		return 0
	}
	var doc struct{ Pid int }
	if json.Unmarshal(b, &doc) != nil {
		return 0
	}
	return doc.Pid
}

// Pgids is the agent group of every session journal in the state dir.
func (p *Proc) Pgids() []int { return Pgids(p.State) }

// Pgids lists the agent groups recorded under state.
func Pgids(state string) []int {
	ents, _ := os.ReadDir(filepath.Join(state, "journal"))
	var out []int
	for _, e := range ents {
		if g := ChildPgid(state, e.Name()); g > 0 {
			out = append(out, g)
		}
	}
	return out
}

// GroupAlive reports whether a live (not zombie) process belongs to group pgid.
func GroupAlive(pgid int) bool {
	ps, err := process.Processes()
	if err != nil {
		return false
	}
	for _, p := range ps {
		if g, err := syscall.Getpgid(int(p.Pid)); err != nil || g != pgid {
			continue
		}
		if st, err := p.Status(); err == nil && len(st) > 0 && st[0] == process.Zombie {
			continue
		}
		return true
	}
	return false
}

// NoStrayGroups fails when any of the process groups still has a live process after a grace
// period.
func NoStrayGroups(t testing.TB, pgids []int) {
	t.Helper()
	for _, g := range pgids {
		WaitFor(t, 10*time.Second, fmt.Sprintf("process group %d to empty", g), func() bool { return !GroupAlive(g) })
	}
}

// Stats reads a daemon's counts through its Debug message. The daemon must run with
// KIRA_RUNNER_DEBUG=1.
func Stats(t testing.TB, tr transport.Transport) *proto.DebugInfo {
	t.Helper()
	ctx, cancel := context.WithTimeout(context.Background(), 10*time.Second)
	defer cancel()
	conn, err := client.Dial(ctx, tr, client.Options{KiraVersion: "chaos"})
	if err != nil {
		t.Fatal(err)
	}
	defer conn.Close()
	info, err := conn.Debug(ctx)
	if err != nil {
		t.Fatal(err)
	}
	return info
}

// RSS is the resident set of process pid in bytes.
func RSS(pid int) (uint64, error) {
	p, err := process.NewProcess(int32(pid))
	if err != nil {
		return 0, err
	}
	m, err := p.MemoryInfo()
	if err != nil {
		return 0, err
	}
	return m.RSS, nil
}

// ConstantGap is the client.Config.Backoff factory for a constant redial gap.
func ConstantGap(d time.Duration) func() backoff.BackOff {
	return func() backoff.BackOff { return backoff.NewConstantBackOff(d) }
}
