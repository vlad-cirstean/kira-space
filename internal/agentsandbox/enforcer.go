package agentsandbox

import (
	"fmt"
	"runtime"
	"slices"
	"sync"
	"sync/atomic"

	"github.com/kirathecat/kira-studio/internal/harness"
)

// NotEnforcedKey is the catalog key shown when the OS cannot enforce a profile.
const NotEnforcedKey = "backend.space.ade.sandbox.notEnforced.body"

// NotEnforcedScriptKey is the catalog key shown when the OS cannot enforce a script's profile.
const NotEnforcedScriptKey = "backend.space.ade.sandbox.notEnforcedScript.body"

// Namer names the agent in sandbox texts; a harness provider satisfies it.
type Namer interface {
	Label() string
}

type Support struct {
	Enforced bool
	Reason   string
}

type Prepared struct {
	Profile, ProfilePath string
	Exec                 *harness.SandboxExec
	Env                  []string
	// AddDirs and Disallowed are the agent permission flags (second layer).
	AddDirs, Disallowed []string
}

// Enforcer applies a policy to a launch; production uses System, flow tests sandboxtest.Fake.
type Enforcer interface {
	Support() Support
	Prepare(p Policy, rt Runtime) (Prepared, error)
	// Watch reports denials for the process tree rooted at pid until stop is called.
	Watch(pid int, runID string, on func(Denial)) (stop func())
	// Release drops what Prepare registered for runID. It is idempotent and covers a run that
	// never reached Watch.
	Release(runID string)
}

func System() Enforcer { return newSystem(runtime.GOOS) }

type system struct {
	goos  string
	hub   *hub
	proxy proxyOnce
	watch *watcher
}

type proxyOnce struct {
	once sync.Once
	p    atomic.Pointer[Proxy]
	err  error
}

func newSystem(goos string) *system {
	h := newHub()
	s := &system{goos: goos, hub: h}
	s.watch = newWatcher(h)
	return s
}

func (s *system) Support() Support {
	if s.goos == "darwin" {
		return Support{Enforced: true}
	}
	return Support{Reason: NotEnforcedKey}
}

func (s *system) Watch(pid int, runID string, on func(Denial)) func() {
	stopHub := s.hub.add(runID, on)
	if s.goos != "darwin" {
		return func() {
			stopHub()
			s.proxy.release(runID)
		}
	}
	stopWatch := s.watch.watch(pid, runID)
	return func() {
		stopWatch()
		stopHub()
		s.proxy.release(runID)
	}
}

func (s *system) Release(runID string) { s.proxy.release(runID) }

// proxyURL registers the run: the agent's model API hosts plus the owner's, when it set any.
func (s *system) proxyURL(p Policy, agent harness.Sandboxed) (string, error) {
	s.proxy.once.Do(func() {
		p, err := StartProxy(s.hub)
		s.proxy.p.Store(p)
		s.proxy.err = err
	})
	if s.proxy.err != nil {
		return "", fmt.Errorf("agentsandbox: proxy: %w", s.proxy.err)
	}
	var exact, suffixes []string
	if agent != nil {
		exact, suffixes = agent.APIHosts(osGetenv)
	}
	if p.Network == NetworkAllowlist {
		e, sfx := SplitHosts(p.Hosts)
		exact, suffixes = append(slices.Clone(exact), e...), append(slices.Clone(suffixes), sfx...)
	}
	return s.proxy.p.Load().Register(p.RunID, HostAllowlist(exact, suffixes)), nil
}

type hub struct {
	mu   sync.Mutex
	runs map[string]*runDenials
}

type runDenials struct {
	on   func(Denial)
	seen map[[2]string]int
}

// MaxDenials bounds the distinct denials a run keeps; the consumer applies it.
const MaxDenials = 50

func newHub() *hub { return &hub{runs: map[string]*runDenials{}} }

func (h *hub) add(runID string, on func(Denial)) func() {
	h.mu.Lock()
	defer h.mu.Unlock()
	h.runs[runID] = &runDenials{on: on, seen: map[[2]string]int{}}
	return func() {
		h.mu.Lock()
		defer h.mu.Unlock()
		delete(h.runs, runID)
	}
}

// Denial.Count is how often (op, target) occurred so far, so the consumer keeps the first of each
// and still counts all.
func (h *hub) emit(runID string, d Denial) bool {
	h.mu.Lock()
	r := h.runs[runID]
	if r == nil {
		h.mu.Unlock()
		return false
	}
	key := [2]string{d.Op, d.Target}
	if _, known := r.seen[key]; known || len(r.seen) < MaxDenials {
		r.seen[key]++
		d.Count = r.seen[key]
	} else {
		d.Count = 2 // past the cap: counts as a repeat, never kept
	}
	on := r.on
	h.mu.Unlock()
	on(d)
	return true
}

func (p *proxyOnce) release(runID string) {
	if pr := p.p.Load(); pr != nil {
		pr.release(runID)
	}
}
