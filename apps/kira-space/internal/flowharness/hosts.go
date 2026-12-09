package flowharness

import (
	"context"
	"encoding/json"
	"errors"
	"io"
	"os"
	"path/filepath"
	"sync"
	"syscall"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/hosts"
	"github.com/kirathecat/kira-studio/internal/runner/transport"
)

// WithHosts puts a second local runner behind the Docker hosts, so a host task runs without an
// engine: the "container" of every host is that runner, its work volume a temp folder (HostWork).
// It implies WithRunner, since the desktop's own runner stays.
func WithHosts() Opt {
	return func(o *options) { o.runner, o.hosts = true, true }
}

// HostWork is the work volume of the stand-in host; "" without WithHosts.
func (a *App) HostWork() string {
	if a.hostStandIn == nil {
		return ""
	}
	return a.hostStandIn.work
}

// CutHostLink drops the link to the stand-in host and refuses every dial until HealHostLink: the
// host goes reconnecting, then offline. The runner and its sessions keep running, as a container
// does behind a lost network.
func (a *App) CutHostLink() { a.hostStandIn.cutLink(true) }

// HealHostLink lets the client dial the stand-in host again.
func (a *App) HealHostLink() { a.hostStandIn.cutLink(false) }

// FailHostStart makes every start of the stand-in host fail with msg after its container runs, as
// an image that fails the host check does: the host lands in error with the container left
// running. "" makes starts work again.
func (a *App) FailHostStart(msg string) {
	s := a.hostStandIn
	s.mu.Lock()
	s.startErr = msg
	s.mu.Unlock()
}

// HostContainerRunning reports whether the stand-in container runs.
func (a *App) HostContainerRunning() bool {
	s := a.hostStandIn
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.st.Running
}

// standIn is a hosts.Backend whose container is a runner on this machine, reached over stdio like
// `docker exec -i <container> kira-runner --stdio`.
type standIn struct {
	runner, state, work string
	startErr            string

	mu   sync.Mutex
	st   hosts.ContainerStatus
	cut  bool
	live []transport.Link
}

func (s *standIn) cutLink(cut bool) {
	s.mu.Lock()
	s.cut = cut
	var drop []transport.Link
	if cut {
		drop, s.live = s.live, nil
	}
	s.mu.Unlock()
	for _, l := range drop {
		_ = l.Close()
	}
}

// cuttable is the stand-in's transport: dials fail while the link is cut.
type cuttable struct {
	inner transport.Transport
	s     *standIn
}

func (c cuttable) Name() string { return c.inner.Name() }

func (c cuttable) Dial(ctx context.Context) (transport.Link, error) {
	c.s.mu.Lock()
	cut := c.s.cut
	c.s.mu.Unlock()
	if cut {
		return nil, errors.New("flowharness: host link cut")
	}
	l, err := c.inner.Dial(ctx)
	if err != nil {
		return nil, err
	}
	c.s.mu.Lock()
	defer c.s.mu.Unlock()
	if c.s.cut {
		_ = l.Close()
		return nil, errors.New("flowharness: host link cut")
	}
	c.s.live = append(c.s.live, l)
	return l, nil
}

func newStandIn(root, runner string) (*standIn, error) {
	s := &standIn{runner: runner, state: filepath.Join(root, "host-runner"), work: filepath.Join(root, "host-work")}
	for _, d := range []string{s.state, s.work} {
		if err := os.MkdirAll(d, 0o755); err != nil {
			return nil, err
		}
	}
	return s, nil
}

func (s *standIn) Build(_ context.Context, _ hosts.Host, log io.Writer) (string, error) {
	_, err := io.WriteString(log, "built stand-in image\n")
	return "kira-dev:flow", err
}

func (s *standIn) Status(context.Context, hosts.Host) (hosts.ContainerStatus, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.st, nil
}

func (s *standIn) Start(_ context.Context, _ hosts.Host, image string) (transport.Transport, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.st = hosts.ContainerStatus{Exists: true, Running: true, Image: image}
	if s.startErr != "" {
		return nil, errors.New(s.startErr)
	}
	return cuttable{inner: transport.ProcStdio{Argv: []string{s.runner, "--stdio", "--state", s.state}, Tag: "docker:flow"}, s: s}, nil
}

// LiveVersions lists nothing: the stand-in container runs one daemon, the current version's,
// which the manager's own link covers.
func (s *standIn) LiveVersions(context.Context, hosts.Host) ([]string, error) { return nil, nil }

// Reach is the stand-in's daemon whatever the version: no other version ever runs here.
func (s *standIn) Reach(hosts.Host, string) transport.Transport {
	return cuttable{inner: transport.ProcStdio{Argv: []string{s.runner, "--stdio", "--state", s.state}, Tag: "docker:flow"}, s: s}
}

func (s *standIn) Stop(context.Context, hosts.Host) error {
	s.mu.Lock()
	s.st.Running = false
	s.mu.Unlock()
	killDaemon(s.state)
	return nil
}

func (s *standIn) Remove(context.Context, hosts.Host, bool) error {
	s.mu.Lock()
	s.st = hosts.ContainerStatus{}
	s.mu.Unlock()
	killDaemon(s.state)
	return nil
}

// killDaemon ends the runner daemon of a state dir; its sessions hang up with it.
func killDaemon(state string) {
	raw, err := os.ReadFile(filepath.Join(state, "state.json"))
	if err != nil {
		return
	}
	var doc struct {
		Pid int `json:"pid"`
	}
	if json.Unmarshal(raw, &doc) == nil && doc.Pid > 0 {
		_ = syscall.Kill(doc.Pid, syscall.SIGKILL)
	}
}
