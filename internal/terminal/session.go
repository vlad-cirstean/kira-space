// A domain package: must not import internal/bridge (layering_test enforces it); the bridge turns
// its errors into ipcerr responses and callbacks into push events.
package terminal

import (
	"errors"
	"os"
	"os/signal"
	"sort"
	"sync"
	"syscall"
	"time"

	"github.com/kirathecat/kira-studio/internal/procroots"
)

const readBufSize = 32 * 1024

// closeGracePeriod is how long Close waits after SIGHUP before SIGKILL, matching closeFlushTimeout
// in internal/shell/closeflush.go. A var so a test can widen it.
var closeGracePeriod = 2 * time.Second

// closeKillWait bounds Close's wait after SIGKILL for readLoop's blocked ptmx.Read, so callers
// never hang on one stuck session.
const closeKillWait = 2 * time.Second

// exitDrain is how long readLoop keeps reading buffered output after the shell exits: a job holding
// the slave never sends EIO.
const exitDrain = 200 * time.Millisecond

// ErrDuplicateSession is Open's error when id is live or another Open for it is still spawning.
var ErrDuplicateSession = errors.New("terminal: session id already in use")

// ErrDetached is what a runner backend's Pump returns when the session ended because this process
// let go of a child that keeps running: the session's end is not the child's, so onEnd is skipped.
var ErrDetached = errors.New("terminal: detached from a running child")

// ErrRegistryClosed is Open's error when CloseAll or the session's own CloseWindow ran mid-spawn;
// the new session is closed.
var ErrRegistryClosed = errors.New("terminal: window or registry closed during open")

// Session is one live PTY child behind a Backend and the single reader goroutine pumping it;
// exported methods are goroutine-safe.
type Session struct {
	id    string
	shell string
	cwd   string
	agent bool
	// windowKey is the owning window, guarded by Registry.mu: Reown moves it.
	windowKey  string
	be         Backend
	onData     func([]byte)
	onExit     func(code int, err error)
	onEnd      func(code int, cause CloseCause)
	cause      CloseCause
	unregister func()

	mu     sync.Mutex
	closed bool // true once Close began or the reader saw the process exit
	done   chan struct{}
}

func (s *Session) ID() string { return s.id }

func (s *Session) PID() int { return s.be.PID() }

func (s *Session) Shell() string { return s.shell }

// liveCwd is the child's current directory, the start cwd when the backend cannot tell.
func (s *Session) liveCwd() string {
	if dir := s.be.Cwd(); dir != "" {
		return dir
	}
	return s.cwd
}

// newSession spawns the login shell at p.Cwd on a local PTY; Registry.Open starts the reader once
// registered, so callbacks never see an unfindable session.
func newSession(p OpenParams) (*Session, error) {
	shellPath := loginShell()
	be, err := startPTY(p, shellPath)
	if err != nil {
		return nil, err
	}
	return sessionOn(p, shellPath, be), nil
}

// sessionOn wraps a started backend in a Session for p.
func sessionOn(p OpenParams, shell string, be Backend) *Session {
	return &Session{
		id:     p.ID,
		shell:  shell,
		cwd:    p.Cwd,
		agent:  p.Agent,
		be:     be,
		onData: p.OnData,
		onExit: p.OnExit,
		onEnd:  p.OnEnd,
		done:   make(chan struct{}),
	}
}

var sighupOnce sync.Once

func handleIgnoredSighup() {
	sighupOnce.Do(func() {
		if signal.Ignored(syscall.SIGHUP) {
			signal.Notify(make(chan os.Signal, 1), syscall.SIGHUP)
		}
	})
}

// readLoop is the one reader goroutine: it pumps the backend into onData, then ends the session.
func (s *Session) readLoop() {
	code, waitErr := s.be.Pump(s.onData)

	s.mu.Lock()
	s.closed = true
	cause := s.cause
	s.mu.Unlock()

	if s.onEnd != nil && !errors.Is(waitErr, ErrDetached) {
		s.onEnd(code, cause)
	}
	s.onExit(code, waitErr)
	// Unregister before done: callers expect the session gone once closeFor returns.
	s.unregister()
	close(s.done)
}

// Write sends b to the pty master; a no-op once closed, since a keystroke can race a shell exit.
func (s *Session) Write(b []byte) error {
	s.mu.Lock()
	closed := s.closed
	s.mu.Unlock()
	if closed {
		return nil
	}
	return s.be.Write(b)
}

// Resize applies cols/rows via TIOCSWINSZ; a no-op once closed, like Write.
func (s *Session) Resize(cols, rows uint16) error {
	s.mu.Lock()
	closed := s.closed
	s.mu.Unlock()
	if closed {
		return nil
	}
	return s.be.Resize(cols, rows)
}

// Close is idempotent; the backend decides how the child ends.
func (s *Session) Close() { s.closeFor(CauseUser) }

// closeFor is Close recording why; the first closer's cause stands.
func (s *Session) closeFor(cause CloseCause) {
	s.mu.Lock()
	if s.closed {
		s.mu.Unlock()
		return
	}
	s.closed = true
	s.cause = cause
	s.mu.Unlock()

	s.be.Stop(cause, s.done)
}

type CloseCause int

const (
	CauseNone CloseCause = iota
	CauseUser
	CauseWindow
	CauseQuit
)

// OpenParams is Registry.Open's args; terminalId is client-supplied so the renderer subscribes
// before Open returns.
type OpenParams struct {
	ID        string
	WindowKey string
	Cwd       string
	Cols      uint16
	Rows      uint16
	// Command, when non-empty, runs as `$SHELL -l -i -c Command`.
	Command string
	// Env is extra environment appended after sessionEnv(); the bridge decides it.
	Env    []string
	Agent  bool
	Script bool
	// RunID is the script run a Script session belongs to; a runner tags the session with it.
	RunID string
	// Backend, when set, is an already running child to adopt instead of spawning one (reattach).
	Backend Backend
	// OnData runs on the reader goroutine per chunk; never concurrently with itself or after
	// OnExit.
	OnData func([]byte)
	// OnExit runs exactly once, on the reader goroutine.
	OnExit func(code int, err error)
	OnEnd  func(code int, cause CloseCause)
	// out is the output pump Open tracks under the registering lock.
	out *outputCoalescer
}

type AgentSession struct {
	ID  string
	Cwd string
}

type Registry struct {
	mu       sync.Mutex
	sessions map[string]*Session
	byWindow map[string]map[string]struct{}
	outs     map[string]*outputCoalescer
	// closed is set by CloseAll; pending maps a reserved id to its window while spawning; doomed
	// marks those whose window closed meanwhile.
	closed  bool
	pending map[string]string
	doomed  map[string]struct{}
	spawn   func(OpenParams) (*Session, error)
	// runner, when set, may take an agent or script session's child; see SetRunnerBackend.
	runner RunnerBackend

	// OnChange runs outside the mutex after an agent session registers or is removed, on its own
	// goroutine, never concurrently with itself; changes during a call coalesce. It fires from
	// remove, not OnExit: readLoop calls onExit before unregister, so OnExit would report a dying
	// session as live.
	OnChange func()

	changeRunning, changeAgain bool
	changeWG                   sync.WaitGroup
}

// notifyChange raises OnChange off the caller's goroutine; a call during a run sets changeAgain.
// Caller must not hold r.mu.
func (r *Registry) notifyChange() {
	fn := r.OnChange
	if fn == nil {
		return
	}
	r.mu.Lock()
	if r.changeRunning {
		r.changeAgain = true
		r.mu.Unlock()
		return
	}
	r.changeRunning = true
	r.changeWG.Add(1)
	r.mu.Unlock()
	go func() {
		defer r.changeWG.Done()
		for {
			fn()
			r.mu.Lock()
			if r.changeAgain {
				r.changeAgain = false
				r.mu.Unlock()
				continue
			}
			r.changeRunning = false
			r.mu.Unlock()
			return
		}
	}()
}

func NewRegistry() *Registry {
	r := &Registry{
		sessions: map[string]*Session{},
		byWindow: map[string]map[string]struct{}{},
		outs:     map[string]*outputCoalescer{},
		pending:  map[string]string{},
		doomed:   map[string]struct{}{},
	}
	r.spawn = r.spawnSession
	return r
}

// RunnerBackend offers an agent or script session's child to another owner. ok false leaves the
// session on a local PTY, so a launch the owner cannot serve (another provider, no runner) behaves
// as before.
type RunnerBackend func(p OpenParams) (be Backend, ok bool, err error)

// SetRunnerBackend installs the runner backend; call before any Open.
func (r *Registry) SetRunnerBackend(fn RunnerBackend) {
	r.mu.Lock()
	defer r.mu.Unlock()
	r.runner = fn
}

func (r *Registry) spawnSession(p OpenParams) (*Session, error) {
	if p.Backend != nil {
		return sessionOn(p, loginShell(), p.Backend), nil
	}
	r.mu.Lock()
	runner := r.runner
	r.mu.Unlock()
	if (p.Agent || p.Script) && runner != nil {
		be, ok, err := runner(p)
		if err != nil {
			return nil, err
		}
		if ok {
			return sessionOn(p, loginShell(), be), nil
		}
	}
	return newSession(p)
}

// Open spawns a session at p.Cwd under p.ID, which must not be live; the id is reserved first so
// concurrent Opens never race.
func (r *Registry) Open(p OpenParams) (*Session, error) {
	r.mu.Lock()
	if r.closed {
		r.mu.Unlock()
		return nil, ErrRegistryClosed
	}
	if _, exists := r.sessions[p.ID]; exists {
		r.mu.Unlock()
		return nil, ErrDuplicateSession
	}
	r.sessions[p.ID] = nil // spawn in flight for this id
	r.pending[p.ID] = p.WindowKey
	r.mu.Unlock()

	sess, err := r.spawn(p)
	r.mu.Lock()
	doomed := r.closed
	_, win := r.doomed[p.ID]
	if win {
		doomed = true
	}
	delete(r.pending, p.ID)
	delete(r.doomed, p.ID)
	if err != nil || doomed {
		delete(r.sessions, p.ID)
		r.mu.Unlock()
		if err != nil {
			return nil, err
		}
		// Close waits on readLoop's done channel, so the loop must run to reap the shell.
		sess.unregister = func() {}
		go sess.readLoop()
		if win {
			sess.closeFor(CauseWindow)
		} else {
			sess.closeFor(CauseQuit)
		}
		return nil, ErrRegistryClosed
	}
	untrack := func() {}
	if pid := sess.PID(); pid > 0 {
		switch {
		case p.Agent:
			untrack = procroots.Agents.Track(pid)
		case p.Script:
			untrack = procroots.Scripts.Track(pid)
		}
	}
	sess.windowKey = p.WindowKey
	sess.unregister = func() {
		r.remove(p.ID)
		untrack()
	}

	r.sessions[p.ID] = sess
	if p.out != nil {
		r.outs[p.ID] = p.out
	}
	if r.byWindow[p.WindowKey] == nil {
		r.byWindow[p.WindowKey] = map[string]struct{}{}
	}
	r.byWindow[p.WindowKey][p.ID] = struct{}{}
	r.mu.Unlock()

	if p.Agent {
		r.notifyChange()
	}

	go sess.readLoop()
	return sess, nil
}

// get returns id's live session or nil, including while a same-id Open is still spawning.
func (r *Registry) get(id string) *Session {
	r.mu.Lock()
	defer r.mu.Unlock()
	return r.sessions[id]
}

func (r *Registry) Cwd(id string) (string, bool) {
	sess := r.get(id)
	if sess == nil {
		return "", false
	}
	return sess.liveCwd(), true
}

func (r *Registry) Write(id string, b []byte) error {
	if sess := r.get(id); sess != nil {
		return sess.Write(b)
	}
	return nil
}

func (r *Registry) Resize(id string, cols, rows uint16) error {
	if sess := r.get(id); sess != nil {
		return sess.Resize(cols, rows)
	}
	return nil
}

// Close kills id's session; a no-op when none is live.
func (r *Registry) Close(id string) { r.closeFor(id, CauseUser) }

func (r *Registry) closeFor(id string, cause CloseCause) {
	if sess := r.get(id); sess != nil {
		sess.closeFor(cause)
	}
}

func (r *Registry) remove(id string) {
	r.mu.Lock()
	sess := r.sessions[id]
	delete(r.sessions, id)
	if sess != nil {
		if m := r.byWindow[sess.windowKey]; m != nil {
			delete(m, id)
			if len(m) == 0 {
				delete(r.byWindow, sess.windowKey)
			}
		}
	}
	r.mu.Unlock()

	if sess != nil && sess.agent {
		r.notifyChange()
	}
}

func (r *Registry) AgentSessions() []AgentSession {
	r.mu.Lock()
	defer r.mu.Unlock()
	out := make([]AgentSession, 0, len(r.sessions))
	for _, sess := range r.sessions {
		if sess != nil && sess.agent {
			out = append(out, AgentSession{ID: sess.id, Cwd: sess.cwd})
		}
	}
	sort.Slice(out, func(i, j int) bool { return out[i].ID < out[j].ID })
	return out
}

// WindowOf returns the window key of id's live session; false for an unknown id.
func (r *Registry) WindowOf(id string) (string, bool) {
	r.mu.Lock()
	defer r.mu.Unlock()
	for windowKey, ids := range r.byWindow {
		if _, ok := ids[id]; ok {
			return windowKey, true
		}
	}
	return "", false
}

func (r *Registry) CloseWindow(key string) {
	r.mu.Lock()
	for id, w := range r.pending {
		if w == key {
			r.doomed[id] = struct{}{}
		}
	}
	ids := make([]string, 0, len(r.byWindow[key]))
	for id := range r.byWindow[key] {
		ids = append(ids, id)
	}
	r.mu.Unlock()

	var wg sync.WaitGroup
	wg.Add(len(ids))
	for _, id := range ids {
		go func(id string) {
			defer wg.Done()
			r.closeFor(id, CauseWindow)
		}(id)
	}
	wg.Wait()
}

// CloseAll closes every live session concurrently: each Close can cost
// closeGracePeriod+2*closeKillWait, so a sequential loop would pay that per terminal.
func (r *Registry) CloseAll() {
	r.mu.Lock()
	r.closed = true
	ids := make([]string, 0, len(r.sessions))
	for id, sess := range r.sessions {
		if sess != nil {
			ids = append(ids, id)
		}
	}
	r.mu.Unlock()

	var wg sync.WaitGroup
	wg.Add(len(ids))
	for _, id := range ids {
		go func(id string) {
			defer wg.Done()
			r.closeFor(id, CauseQuit)
		}(id)
	}
	wg.Wait()
	r.changeWG.Wait()
}
