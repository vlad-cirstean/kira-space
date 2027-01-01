// Package standin stands in for what a test machine lacks: a Docker host and a private LAN. The
// flow harness and the test build of the backend share it.
package standin

import (
	"context"
	"errors"
	"io"
	"sync"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/hosts"
	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/runner/transport"
)

var errCut = errors.New("standin: host link cut")

// Host is a hosts.Backend whose container is a runner on this machine, reached over stdio like
// `docker exec -i <container> kira-runner --stdio`.
type Host struct {
	runner, state, work string

	mu       sync.Mutex
	startErr string
	st       hosts.ContainerStatus
	cut      bool
	live     []transport.Link
}

// NewHost plays a host with the runner binary, keeping its daemon state in state and its work
// volume in work.
func NewHost(runner, state, work string) (*Host, error) {
	for _, d := range []string{state, work} {
		if err := fileservice.Host().MkdirAll(d); err != nil {
			return nil, err
		}
	}
	return &Host{runner: runner, state: state, work: work}, nil
}

// Runner is the binary the host runs.
func (s *Host) Runner() string { return s.runner }

// Work is the work volume.
func (s *Host) Work() string { return s.work }

// State is the daemon's state dir.
func (s *Host) State() string { return s.state }

// CutLink drops the link and refuses every dial while cut: the host goes reconnecting, then
// offline. The runner and its sessions keep running, as a container does behind a lost network.
func (s *Host) CutLink(cut bool) {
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

// FailStart makes every start fail with msg after its container runs, as an image that fails the
// host check does: the host lands in error with the container left running. "" lets starts work.
func (s *Host) FailStart(msg string) {
	s.mu.Lock()
	s.startErr = msg
	s.mu.Unlock()
}

// Running reports whether the container runs.
func (s *Host) Running() bool {
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.st.Running
}

// cuttable is the stand-in's transport: dials fail while the link is cut.
type cuttable struct {
	inner transport.Transport
	s     *Host
}

func (c cuttable) Name() string { return c.inner.Name() }

func (c cuttable) Dial(ctx context.Context) (transport.Link, error) {
	c.s.mu.Lock()
	cut := c.s.cut
	c.s.mu.Unlock()
	if cut {
		return nil, errCut
	}
	l, err := c.inner.Dial(ctx)
	if err != nil {
		return nil, err
	}
	c.s.mu.Lock()
	defer c.s.mu.Unlock()
	if c.s.cut {
		_ = l.Close()
		return nil, errCut
	}
	c.s.live = append(c.s.live, l)
	return l, nil
}

func (s *Host) link() transport.Transport {
	return cuttable{inner: transport.ProcStdio{Argv: []string{s.runner, "--stdio", "--state", s.state}, Tag: "docker:flow"}, s: s}
}

func (s *Host) Build(_ context.Context, _ hosts.Host, log io.Writer) (string, error) {
	_, err := io.WriteString(log, "built stand-in image\n")
	return "kira-dev:flow", err
}

func (s *Host) Status(context.Context, hosts.Host) (hosts.ContainerStatus, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.st, nil
}

func (s *Host) Start(_ context.Context, _ hosts.Host, image string) (transport.Transport, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.st = hosts.ContainerStatus{Exists: true, Running: true, Image: image}
	if s.startErr != "" {
		return nil, errors.New(s.startErr)
	}
	return s.link(), nil
}

// LiveVersions lists nothing: the stand-in container runs one daemon, the current version's,
// which the manager's own link covers.
func (s *Host) LiveVersions(context.Context, hosts.Host) ([]string, error) { return nil, nil }

// Reach is the stand-in's daemon whatever the version: no other version ever runs here.
func (s *Host) Reach(hosts.Host, string) transport.Transport { return s.link() }

func (s *Host) Stop(context.Context, hosts.Host) error {
	s.mu.Lock()
	s.st.Running = false
	s.mu.Unlock()
	rig.KillDaemon(s.state)
	return nil
}

func (s *Host) Remove(context.Context, hosts.Host, bool) error {
	s.mu.Lock()
	s.st = hosts.ContainerStatus{}
	s.mu.Unlock()
	rig.KillDaemon(s.state)
	return nil
}
