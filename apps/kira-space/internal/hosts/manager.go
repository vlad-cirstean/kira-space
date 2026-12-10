package hosts

import (
	"bytes"
	"context"
	"errors"
	"fmt"
	"io"
	"slices"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/internal/runner/client"
	"github.com/kirathecat/kira-studio/internal/runner/pack"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
	"github.com/kirathecat/kira-studio/internal/runner/transport"
)

// State of one host, as Settings and the task badges show it.
type State string

const (
	StateAbsent       State = "absent"       // no container yet
	StateBuilding     State = "building"     // image build running
	StateStopped      State = "stopped"      // container exists, not running
	StateStarting     State = "starting"     // container starting, runner not yet answering
	StateConnected    State = "connected"    // runner link up, sessions attached
	StateReconnecting State = "reconnecting" // link lost, dialing again
	StateOffline      State = "offline"      // engine or container unreachable; still dialing
	StateError        State = "error"        // needs the user: see Reason
)

// ConnectTimeout bounds how long Start waits for the runner link.
const ConnectTimeout = 30 * time.Second

// Refusals Manager returns to its caller.
var (
	ErrNotStarted = errors.New("hosts: host is not started")
	// ErrNoDaemon: no daemon of that runner version holds a session in the container.
	ErrNoDaemon     = errors.New("hosts: no runner daemon of that version")
	ErrSessionsLive = errors.New("hosts: host has live sessions")
	// ErrRunnerSilent: the host's runner cannot say whether sessions run, so Recreate and Remove
	// refuse. Stopping the host first ends them.
	ErrRunnerSilent = errors.New("hosts: host runner cannot be asked")
	// ErrOffline is Ready's answer for a host whose runner link is down.
	ErrOffline = errors.New("host is offline")
	// ErrEngineDown is what a Backend wraps when the engine cannot be reached.
	ErrEngineDown = errors.New("hosts: engine not reachable")
)

// ContainerStatus is what the engine says about a host's container.
type ContainerStatus struct {
	Exists, Running bool
	Image           string // ref the container was created from
}

// Backend is the engine side of a host: image, container, and the transport to its runner. Docker
// is the one implementation (dockerhost.Backend); tests and flows put a local runner behind it.
type Backend interface {
	// Build makes the image for h, writing progress to log, and returns its ref.
	Build(ctx context.Context, h Host, log io.Writer) (string, error)
	Status(ctx context.Context, h Host) (ContainerStatus, error)
	// Start leaves h's container running from image (created when absent) and returns the
	// transport to its runner. A Backend wraps ErrEngineDown when the engine is not there.
	Start(ctx context.Context, h Host, image string) (transport.Transport, error)
	Stop(ctx context.Context, h Host) error
	// Remove deletes the container; withVolumes also deletes the work and home volumes.
	Remove(ctx context.Context, h Host, withVolumes bool) error
	// LiveVersions lists the runner versions in h's running container that hold a live session:
	// every daemon, not only the current version's, since a container keeps one daemon per runner
	// version side by side. A container that does not run lists none.
	LiveVersions(ctx context.Context, h Host) ([]string, error)
	// Reach is the transport to the daemon of runner version ver in h's container.
	Reach(h Host, ver string) transport.Transport
}

// Info is a host's state for the UI.
type Info struct {
	State  State
	Reason string // set with StateError
	Image  string // last built image ref
	// RunnerVersion is the version the runner in the container reported at its handshake.
	RunnerVersion string
	// RecreatePending: the container runs an older image than the last build. Recreate it when no
	// session is live.
	RecreatePending bool
}

// Manager owns one runner connection per host: the state machine over Backend and client.Client.
type Manager struct {
	Hosts       interface{ Get(id string) (Host, error) }
	Backend     Backend
	Seqs        client.SeqStore
	KiraVersion string
	// onChange is called after every state change (the `kira:hosts:changed` push in Part 16); set
	// through SetOnChange, as runner clients may already be reporting state.
	onChange func(id string, info Info)
	// Peer answers the streams host id's runner opens to the desktop (reverse pack streams, MCP
	// calls). Nil leaves them unanswered.
	Peer func(id string) func(ctx context.Context, first proto.Message, st pack.HalfCloser)
	// Tune adjusts the client config of each new link (backoff and offline threshold in tests).
	Tune func(*client.Config)

	mu      sync.Mutex
	entries map[string]*entry
}

type entry struct {
	run    sync.Mutex // one transition (build, start, stop, recreate, remove) at a time
	info   Info
	client *client.Client
	// olders are the links to daemons of earlier runner versions, by version.
	olders map[string]*client.Client
	log    capBuffer
}

const buildLogCap = 256 << 10

// capBuffer keeps the newest buildLogCap bytes of a build log.
type capBuffer struct {
	mu  sync.Mutex
	buf bytes.Buffer
}

func (b *capBuffer) Write(p []byte) (int, error) {
	b.mu.Lock()
	defer b.mu.Unlock()
	b.buf.Write(p)
	if over := b.buf.Len() - buildLogCap; over > 0 {
		b.buf.Next(over)
	}
	return len(p), nil
}

func (b *capBuffer) Clear() {
	b.mu.Lock()
	defer b.mu.Unlock()
	b.buf = bytes.Buffer{}
}

func (b *capBuffer) String() string {
	b.mu.Lock()
	defer b.mu.Unlock()
	return b.buf.String()
}

func (m *Manager) entry(id string) *entry {
	m.mu.Lock()
	defer m.mu.Unlock()
	if m.entries == nil {
		m.entries = map[string]*entry{}
	}
	e, ok := m.entries[id]
	if !ok {
		e = &entry{info: Info{State: StateAbsent}}
		m.entries[id] = e
	}
	return e
}

// Info is the host's last known state; it asks no engine.
func (m *Manager) Info(id string) Info {
	m.mu.Lock()
	defer m.mu.Unlock()
	if e, ok := m.entries[id]; ok {
		return e.info
	}
	return Info{State: StateAbsent}
}

// Ready is nil unless the host's link is down (reconnecting or offline): work that needs the host
// now refuses at once instead of waiting for a reconnect. A host never started is ready, since the
// work starts it.
func (m *Manager) Ready(id string) error {
	switch m.Info(id).State {
	case StateReconnecting, StateOffline:
		return ErrOffline
	}
	return nil
}

// BuildLog is the newest part of the host's image build output.
func (m *Manager) BuildLog(id string) string { return m.entry(id).log.String() }

// SetOnChange installs the change callback; safe while clients run.
func (m *Manager) SetOnChange(fn func(id string, info Info)) {
	m.mu.Lock()
	m.onChange = fn
	m.mu.Unlock()
}

func (m *Manager) update(id string, e *entry, fn func(*Info)) {
	m.mu.Lock()
	before := e.info
	fn(&e.info)
	after := e.info
	onChange := m.onChange
	m.mu.Unlock()
	if after != before && onChange != nil {
		onChange(id, after)
	}
}

// fail records err on the host and returns the new info with err.
func (m *Manager) fail(id string, e *entry, err error) (Info, error) {
	m.update(id, e, func(i *Info) {
		if errors.Is(err, ErrEngineDown) {
			i.State, i.Reason = StateOffline, ""
			return
		}
		i.State, i.Reason = StateError, err.Error()
	})
	return m.Info(id), err
}

// Build makes the host's image and notes the ref. The container is untouched; a running one
// reports RecreatePending when its image differs.
func (m *Manager) Build(ctx context.Context, id string) (Info, error) {
	h, err := m.Hosts.Get(id)
	if err != nil {
		return Info{}, err
	}
	e := m.entry(id)
	e.run.Lock()
	defer e.run.Unlock()
	return m.build(ctx, id, h, e)
}

func (m *Manager) build(ctx context.Context, id string, h Host, e *entry) (Info, error) {
	prev := m.Info(id)
	m.update(id, e, func(i *Info) { i.State, i.Reason = StateBuilding, "" })
	e.log.Clear()
	ref, err := m.Backend.Build(ctx, h, &e.log)
	if err != nil {
		m.update(id, e, func(i *Info) { *i = prev })
		return m.fail(id, e, fmt.Errorf("build image: %w", err))
	}
	st, err := m.Backend.Status(ctx, h)
	if err != nil {
		return m.fail(id, e, err)
	}
	m.update(id, e, func(i *Info) {
		i.Image = ref
		i.RecreatePending = st.Exists && st.Image != ref
		i.State, i.Reason = settled(prev.State, st), ""
	})
	return m.Info(id), nil
}

// settled is the state after a build: a live link keeps its state, else the container says.
func settled(prev State, st ContainerStatus) State {
	switch {
	case prev == StateConnected || prev == StateReconnecting || prev == StateOffline:
		return prev
	case st.Exists:
		return StateStopped
	}
	return StateAbsent
}

// Start leaves the container running and the runner connected, building the image first when it
// was never built. It returns once the link is up.
func (m *Manager) Start(ctx context.Context, id string) (Info, error) {
	h, err := m.Hosts.Get(id)
	if err != nil {
		return Info{}, err
	}
	e := m.entry(id)
	e.run.Lock()
	defer e.run.Unlock()
	return m.start(ctx, id, h, e)
}

func (m *Manager) start(ctx context.Context, id string, h Host, e *entry) (Info, error) {
	if m.Info(id).Image == "" {
		if _, err := m.build(ctx, id, h, e); err != nil {
			return m.Info(id), err
		}
	}
	image := m.Info(id).Image
	m.update(id, e, func(i *Info) { i.State, i.Reason = StateStarting, "" })
	tr, err := m.Backend.Start(ctx, h, image)
	if err != nil {
		return m.fail(id, e, err)
	}
	if e.client == nil {
		e.client = m.newClient(id, e, tr)
	}
	wait, cancel := context.WithTimeout(ctx, ConnectTimeout)
	defer cancel()
	conn, err := e.client.Wait(wait)
	if err != nil {
		// An unreachable runner is offline (the link keeps dialing); only a refusal needs the user.
		if s, _ := e.client.State(); s == client.StateFailed {
			return m.fail(id, e, fmt.Errorf("runner: %w", err))
		}
		return m.Info(id), fmt.Errorf("runner of host %s did not answer: %w", id, err)
	}
	st, _ := m.Backend.Status(ctx, h)
	m.update(id, e, func(i *Info) {
		i.State, i.Reason = StateConnected, ""
		i.RunnerVersion = conn.Info().RunnerVersion
		i.RecreatePending = st.Image != "" && st.Image != image
	})
	return m.Info(id), nil
}

func (m *Manager) newClient(id string, e *entry, tr transport.Transport) *client.Client {
	cfg := client.Config{
		Transport: tr, Store: m.Seqs, Options: client.Options{KiraVersion: m.KiraVersion},
		OnState: func(s client.State, err error) { m.linkState(id, e, s, err) },
	}
	if m.Peer != nil {
		cfg.Options.OnPeerStream = m.Peer(id)
	}
	if m.Tune != nil {
		m.Tune(&cfg)
	}
	return client.New(cfg)
}

// linkState maps the runner link's state onto the host's.
func (m *Manager) linkState(id string, e *entry, s client.State, err error) {
	m.update(id, e, func(i *Info) {
		switch s {
		case client.StateConnected:
			i.State, i.Reason = StateConnected, ""
		case client.StateReconnecting:
			i.State, i.Reason = StateReconnecting, ""
		case client.StateOffline:
			i.State, i.Reason = StateOffline, ""
		case client.StateFailed:
			i.State, i.Reason = StateError, fmt.Sprint(err)
		}
	})
}

// ClientIfStarted is Client for a caller that must never start the host: a stopped, absent or
// failed host answers ErrNotStarted.
func (m *Manager) ClientIfStarted(id string) (*client.Client, error) {
	e := m.entry(id)
	e.run.Lock()
	defer e.run.Unlock()
	if s := m.Info(id).State; e.client == nil || s == StateStopped || s == StateError {
		return nil, ErrNotStarted
	}
	return e.client, nil
}

// Client returns the runner client of h, starting the host first when it is not connected: the
// first task launch starts the container.
func (m *Manager) Client(ctx context.Context, id string) (*client.Client, error) {
	h, err := m.Hosts.Get(id)
	if err != nil {
		return nil, err
	}
	e := m.entry(id)
	e.run.Lock()
	defer e.run.Unlock()
	if e.client == nil || m.Info(id).State == StateStopped || m.Info(id).State == StateError {
		if _, err := m.start(ctx, id, h, e); err != nil {
			return nil, err
		}
	}
	return e.client, nil
}

// Existing is the runner client of h when one was started; it never starts the host.
func (m *Manager) Existing(id string) (*client.Client, error) {
	e := m.entry(id)
	e.run.Lock()
	defer e.run.Unlock()
	if e.client == nil {
		return nil, ErrNotStarted
	}
	return e.client, nil
}

// live reports whether the runner holds a running session. A container that does not run holds
// none. A running container whose link is down (desktop restarted, docker exec dropped) is
// reconnected first: when the runner cannot be asked, live fails rather than assume idle, so
// Recreate and Remove never kill agents they cannot see.
func (m *Manager) live(ctx context.Context, id string, h Host, e *entry) (bool, error) {
	st, err := m.Backend.Status(ctx, h)
	if err != nil {
		return false, err
	}
	if !st.Running {
		return false, nil
	}
	fresh := e.client == nil
	if fresh {
		tr, err := m.Backend.Start(ctx, h, st.Image)
		if errors.Is(err, ErrEngineDown) {
			return false, err
		}
		if err != nil {
			return false, fmt.Errorf("host %s: %w: %w", id, ErrRunnerSilent, err)
		}
		e.client = m.newClient(id, e, tr)
	}
	wait, cancel := context.WithTimeout(ctx, ConnectTimeout)
	defer cancel()
	if _, err := e.client.Wait(wait); err != nil {
		if fresh {
			m.closeClient(e) // the link this check opened keeps redialing a broken runner
		}
		return false, fmt.Errorf("host %s: %w: %w", id, ErrRunnerSilent, err)
	}
	list, err := e.client.List(ctx)
	if err != nil {
		return false, err
	}
	for _, s := range list {
		if s.Running {
			return true, nil
		}
	}
	// An older desktop's daemon keeps its agents when a newer runner version starts its own.
	busy, err := m.Backend.LiveVersions(ctx, h)
	if err != nil {
		return false, fmt.Errorf("host %s: %w: %w", id, ErrRunnerSilent, err)
	}
	return len(busy) > 0, nil
}

// Running reports whether host id's container runs now. It never starts the host.
func (m *Manager) Running(ctx context.Context, id string) bool {
	h, err := m.Hosts.Get(id)
	if err != nil {
		return false
	}
	st, err := m.Backend.Status(ctx, h)
	return err == nil && st.Running
}

// LiveVersions lists the runner versions of host id's container that hold a live session, every
// daemon's. It never starts the host.
func (m *Manager) LiveVersions(ctx context.Context, id string) ([]string, error) {
	h, err := m.Hosts.Get(id)
	if err != nil {
		return nil, err
	}
	return m.Backend.LiveVersions(ctx, h)
}

// Older is the link to the daemon of runner version ver in host id's container, for a session an
// earlier desktop started. ErrNoDaemon: that daemon holds no session. It never starts the host.
func (m *Manager) Older(ctx context.Context, id, ver string) (*client.Client, error) {
	h, err := m.Hosts.Get(id)
	if err != nil {
		return nil, err
	}
	e := m.entry(id)
	e.run.Lock()
	defer e.run.Unlock()
	busy, err := m.Backend.LiveVersions(ctx, h)
	if err != nil {
		return nil, err
	}
	// A cached link to a daemon without sessions is dropped: redialing would start it again.
	if !slices.Contains(busy, ver) {
		if c, ok := e.olders[ver]; ok {
			c.Close()
			delete(e.olders, ver)
		}
		return nil, ErrNoDaemon
	}
	if c, ok := e.olders[ver]; ok {
		return c, nil
	}
	cfg := client.Config{
		Transport: m.Backend.Reach(h, ver), Store: m.Seqs, Options: client.Options{KiraVersion: m.KiraVersion},
	}
	if m.Peer != nil {
		cfg.Options.OnPeerStream = m.Peer(id)
	}
	if m.Tune != nil {
		m.Tune(&cfg)
	}
	c := client.New(cfg)
	if e.olders == nil {
		e.olders = map[string]*client.Client{}
	}
	e.olders[ver] = c
	return c, nil
}

// Stop stops the container. Agents in it end with it; sessions reattach nowhere until Start.
func (m *Manager) Stop(ctx context.Context, id string) (Info, error) {
	h, err := m.Hosts.Get(id)
	if err != nil {
		return Info{}, err
	}
	e := m.entry(id)
	e.run.Lock()
	defer e.run.Unlock()
	m.closeClient(e)
	if err := m.Backend.Stop(ctx, h); err != nil {
		return m.fail(id, e, err)
	}
	m.update(id, e, func(i *Info) { i.State, i.Reason, i.RunnerVersion = StateStopped, "", "" })
	return m.Info(id), nil
}

func (m *Manager) closeClient(e *entry) {
	for v, c := range e.olders {
		c.Close()
		delete(e.olders, v)
	}
	if e.client != nil {
		e.client.Close()
		e.client = nil
	}
}

// Recreate replaces the container with one from the last built image. Volumes stay, so the
// agent stays signed in. A live session refuses it.
func (m *Manager) Recreate(ctx context.Context, id string) (Info, error) {
	h, err := m.Hosts.Get(id)
	if err != nil {
		return Info{}, err
	}
	e := m.entry(id)
	e.run.Lock()
	defer e.run.Unlock()
	if live, err := m.live(ctx, id, h, e); err != nil {
		return m.Info(id), err
	} else if live {
		return m.Info(id), ErrSessionsLive
	}
	m.closeClient(e)
	if err := m.Backend.Remove(ctx, h, false); err != nil {
		return m.fail(id, e, err)
	}
	return m.start(ctx, id, h, e)
}

// Remove deletes the container and its volumes. A live session refuses it.
func (m *Manager) Remove(ctx context.Context, id string) error {
	h, err := m.Hosts.Get(id)
	if err != nil {
		return err
	}
	e := m.entry(id)
	e.run.Lock()
	defer e.run.Unlock()
	if live, err := m.live(ctx, id, h, e); err != nil {
		return err
	} else if live {
		return ErrSessionsLive
	}
	m.closeClient(e)
	if err := m.Backend.Remove(ctx, h, true); err != nil {
		_, err = m.fail(id, e, err)
		return err
	}
	m.mu.Lock()
	delete(m.entries, id)
	m.mu.Unlock()
	return nil
}

// Close ends every runner link. Containers and agents keep running.
func (m *Manager) Close() {
	m.mu.Lock()
	es := make([]*entry, 0, len(m.entries))
	for _, e := range m.entries {
		es = append(es, e)
	}
	m.mu.Unlock()
	for _, e := range es {
		e.run.Lock()
		m.closeClient(e)
		e.run.Unlock()
	}
}
