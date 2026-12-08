package flowharness

import (
	"context"
	"encoding/json"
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

// standIn is a hosts.Backend whose container is a runner on this machine, reached over stdio like
// `docker exec -i <container> kira-runner --stdio`.
type standIn struct {
	runner, state, work string

	mu sync.Mutex
	st hosts.ContainerStatus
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
	return transport.ProcStdio{Argv: []string{s.runner, "--stdio", "--state", s.state}, Tag: "docker:flow"}, nil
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
