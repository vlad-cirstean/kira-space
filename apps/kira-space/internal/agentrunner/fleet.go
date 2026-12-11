package agentrunner

import (
	"context"
	"errors"
	"fmt"
	"sync"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/livework"
	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/procgroup"
	"github.com/kirathecat/kira-studio/internal/terminal"
)

// Fleet routes agent terminals and headless runs between the local Host and the Hosts of Docker
// hosts. A terminal or run id is placed on a host before its launch; an id never placed is local.
type Fleet struct {
	Local *Host
	// Remote describes the runner of Docker host hostID, starting that host when it is down.
	Remote func(ctx context.Context, hostID string) (*Remote, error)
	// Running reports whether Docker host hostID's container runs now, without starting it. Nil
	// means every host is asked.
	Running func(ctx context.Context, hostID string) bool

	mu      sync.Mutex
	remotes map[string]*Host
	where   map[string]string // terminal or run id to host id, absent for local

	stopping bool // a quit that ends every session is in progress
}

// ErrNoRemote: the Fleet has no way to reach Docker hosts.
var ErrNoRemote = errors.New("agent runner: no docker hosts configured")

// failedRun is the run of a host that cannot be reached.
type failedRun struct{ err error }

func (r failedRun) Run(context.Context, []string, procgroup.Opts) (procgroup.Exit, error) {
	return procgroup.Exit{}, r.err
}

func (r failedRun) Follow(context.Context, procgroup.Opts) (procgroup.Exit, error) {
	return procgroup.Exit{}, r.err
}

// Place says which host serves id's next launch; the local host (or "") clears it.
func (f *Fleet) Place(id, hostID string) {
	f.mu.Lock()
	defer f.mu.Unlock()
	if f.where == nil {
		f.where = map[string]string{}
	}
	if hostID == "" || hostID == LocalHostID {
		delete(f.where, id)
		return
	}
	f.where[id] = hostID
}

func (f *Fleet) placed(id string) string {
	f.mu.Lock()
	defer f.mu.Unlock()
	return f.where[id]
}

// For is the Host of hostID: the local one for "" and LocalHostID. A Docker host's Host is rebuilt
// when the Manager hands out a new link.
func (f *Fleet) For(ctx context.Context, hostID string) (*Host, error) {
	if hostID == "" || hostID == LocalHostID {
		return f.Local, nil
	}
	if f.Remote == nil {
		return nil, ErrNoRemote
	}
	rm, err := f.Remote(ctx, hostID)
	if err != nil {
		return nil, err
	}
	f.mu.Lock()
	defer f.mu.Unlock()
	if h, ok := f.remotes[hostID]; ok && h.cfg.Remote.Client == rm.Client {
		return h, nil
	}
	cfg := f.Local.cfg
	cfg.Remote = rm
	h := New(cfg)
	if f.remotes == nil {
		f.remotes = map[string]*Host{}
	}
	if f.stopping {
		h.SetStopping()
	}
	f.remotes[hostID] = h
	return h, nil
}

// known are the Hosts built so far, local first.
func (f *Fleet) known() []*Host {
	f.mu.Lock()
	defer f.mu.Unlock()
	out := make([]*Host, 1, 1+len(f.remotes))
	out[0] = f.Local
	for _, h := range f.remotes {
		out = append(out, h)
	}
	return out
}

// hostOf is the host that serves id: the one it was placed on, else the one whose session row it
// owns (a run or terminal an earlier life started), else the local host.
func (f *Fleet) hostOf(id string) (*Host, error) {
	hid := f.placed(id)
	if hid == "" {
		hid = f.rowHost(id)
	}
	if hid != "" {
		return f.For(context.Background(), hid)
	}
	return f.Local, nil
}

// rowHost is the Docker host that owns session id's row; "" for a local or unknown session.
func (f *Fleet) rowHost(id string) string {
	if f.Local.cfg.Store == nil {
		return ""
	}
	hid, ok, err := f.Local.cfg.Store.HostOf(id)
	if err != nil || !ok || hid == LocalHostID {
		return ""
	}
	return hid
}

// HostOfSession is the host that owns session id's row, LocalHostID for a local or unknown one.
func (f *Fleet) HostOfSession(id string) string {
	if hid := f.rowHost(id); hid != "" {
		return hid
	}
	return LocalHostID
}

// Rejoin builds the Host of every running Docker host that owns session rows, so the sessions an
// earlier life left there are seen by Reattach, HeldRuns and Links. A stopped host stays stopped.
// Errors are per host; the others are still joined.
func (f *Fleet) Rejoin(ctx context.Context) error {
	if f.Local.cfg.Store == nil || f.Remote == nil {
		return nil
	}
	ids, err := f.Local.cfg.Store.HostIDs()
	if err != nil {
		return err
	}
	var (
		wg   sync.WaitGroup
		mu   sync.Mutex
		errs []error
	)
	for _, id := range ids {
		if id == LocalHostID || (f.Running != nil && !f.Running(ctx, id)) {
			continue
		}
		wg.Add(1)
		go func() {
			defer wg.Done()
			if _, err := f.For(ctx, id); err != nil {
				mu.Lock()
				errs = append(errs, fmt.Errorf("host %s: %w", id, err))
				mu.Unlock()
			}
		}()
	}
	wg.Wait()
	return errors.Join(errs...)
}

// Compose routes a launch to its host's Compose.
func (f *Fleet) Compose(next func(provider, terminalID, cwd, command, configFile string, addDirs []string) (string, []string, error)) func(provider, terminalID, cwd, command, configFile string, addDirs []string) (string, []string, error) {
	local := f.Local.Compose(next)
	return func(provider, terminalID, cwd, command, configFile string, addDirs []string) (string, []string, error) {
		h, err := f.hostOf(terminalID)
		if err != nil {
			return "", nil, fmt.Errorf("host %s: %w", f.placed(terminalID), err)
		}
		if h == f.Local {
			return local(provider, terminalID, cwd, command, configFile, addDirs)
		}
		return h.Compose(next)(provider, terminalID, cwd, command, configFile, addDirs)
	}
}

// Backend is the registry's runner backend: a marked agent launch starts on its placed host, a
// script on the local runner.
func (f *Fleet) Backend(p terminal.OpenParams) (terminal.Backend, bool, error) {
	if p.Script { // scripts never run on a Docker host
		return f.Local.ScriptBackend(p)
	}
	h, err := f.hostOf(p.ID)
	if err != nil {
		return nil, false, fmt.Errorf("host %s: %w", f.placed(p.ID), err)
	}
	return h.Backend(p)
}

// Detaches reports whether quitting leaves terminalID's agent running on its runner.
func (f *Fleet) Detaches(terminalID string) bool {
	for _, h := range f.known() {
		if h.Detaches(terminalID) {
			return true
		}
	}
	return false
}

// SetStopping makes the quit in progress end every session on every host instead of detaching it.
func (f *Fleet) SetStopping() {
	f.mu.Lock()
	f.stopping = true
	f.mu.Unlock()
	for _, h := range f.known() {
		h.SetStopping()
	}
}

// Held is the sessions this desktop follows on every host, from memory.
func (f *Fleet) Held() []livework.Item {
	var out []livework.Item
	for _, h := range f.known() {
		out = append(out, h.Held()...)
	}
	return out
}

// Links are the running daemons of every host built so far.
func (f *Fleet) Links(ctx context.Context) []livework.Link {
	hosts := f.known()
	out := make([]livework.Link, 0, len(hosts))
	for _, h := range hosts {
		out = append(out, h.Links(ctx)...)
	}
	return out
}

// Keeps reports whether a quit in keep mode leaves item running, per its host.
func (f *Fleet) Keeps(it livework.Item) bool {
	for _, h := range f.known() {
		if h.ID() == it.Host {
			return h.Keeps(it)
		}
	}
	return true
}

// Reattach adopts a session of host hostID that an earlier life started.
func (f *Fleet) Reattach(ctx context.Context, hostID, terminalID, provider, cwd string) (terminal.Backend, error) {
	h, err := f.For(ctx, hostID)
	if err != nil {
		return nil, err
	}
	return h.Reattach(terminalID, provider, cwd)
}

// MCPPorts are the local runner's proxy ports; a host task asks its own host through For.
func (f *Fleet) MCPPorts(ctx context.Context, provider string) (agent, db int, ok bool) {
	return f.Local.MCPPorts(ctx, provider)
}

// LocalUp says the local runner answers one port request; unlike HeldRuns it writes no rows and
// does not ask the Docker hosts.
func (f *Fleet) LocalUp(ctx context.Context) bool {
	return f.Local.LocalUp(ctx)
}

// NewRunGap is the local runner's NewRun for output that is stored.
func (f *Fleet) NewRunGap(runID string, detach func(context.Context) bool, onGap func()) harness.Reattachable {
	return f.Local.NewRunGap(runID, detach, onGap)
}

// NewRun is the runner session of one headless run, on its placed host.
func (f *Fleet) NewRun(runID string, detach func(context.Context) bool) harness.Reattachable {
	h, err := f.hostOf(runID)
	if err != nil {
		return failedRun{err}
	}
	return h.NewRun(runID, detach)
}

// HeldRuns lists the runs the runners still hold, every known host's.
func (f *Fleet) HeldRuns(ctx context.Context) ([]string, error) {
	var all []string
	var errs []error
	for _, h := range f.known() {
		ids, err := h.HeldRuns(ctx)
		if err != nil {
			errs = append(errs, err)
			continue
		}
		all = append(all, ids...)
	}
	return all, errors.Join(errs...)
}

// DropRun forgets a run on its placed host.
func (f *Fleet) DropRun(ctx context.Context, runID string) {
	h, err := f.hostOf(runID)
	if err != nil {
		return
	}
	h.DropRun(ctx, runID)
}

// Close detaches every host the Fleet built.
func (f *Fleet) Close() {
	for _, h := range f.known() {
		h.Close()
	}
}
