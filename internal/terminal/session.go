// A domain package: must not import internal/bridge (layering_test enforces it); the bridge turns
// its errors into ipcerr responses and callbacks into push events.
package terminal

import (
	"errors"
	"log/slog"
	"os"
	"os/exec"
	"os/signal"
	"sort"
	"sync"
	"syscall"
	"time"

	"github.com/creack/pty"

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

// ErrRegistryClosed is Open's error when CloseAll or the session's own CloseWindow ran mid-spawn;
// the new session is closed.
var ErrRegistryClosed = errors.New("terminal: window or registry closed during open")

// Session is one live PTY: the process, the master fd and the single reader goroutine owning both;
// exported methods are goroutine-safe.
type Session struct {
	id    string
	shell string
	cwd   string
	agent bool
	// windowKey is the owning window, guarded by Registry.mu: Reown moves it.
	windowKey  string
	cmd        *exec.Cmd
	ptmx       *os.File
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

func (s *Session) PID() int { return s.cmd.Process.Pid }

func (s *Session) Shell() string { return s.shell }

// newSession spawns the login shell at p.Cwd; Registry.Open starts the reader once registered, so
// callbacks never see an unfindable session.
func newSession(p OpenParams) (*Session, error) {
	handleIgnoredSighup()
	shellPath := loginShell()
	args := []string{"-l", "-i"}
	if p.Command != "" {
		args = append(args, "-c", p.Command)
	}
	cmd := exec.Command(shellPath, args...)
	cmd.Dir = p.Cwd
	cmd.Env = append(os.Environ(), sessionEnv()...)
	cmd.Env = append(cmd.Env, p.Env...)
	// Setsid makes the shell a process-group leader so Close signals the whole group; dash, disown
	// and nohup jobs outlive it.
	cmd.SysProcAttr = &syscall.SysProcAttr{Setsid: true}

	ptmx, err := pty.StartWithSize(cmd, &pty.Winsize{Rows: p.Rows, Cols: p.Cols})
	if err != nil {
		return nil, err
	}
	ptmx, err = pollablePtmx(ptmx)
	if err != nil {
		_ = cmd.Process.Kill()
		_ = cmd.Wait()
		return nil, err
	}

	return &Session{
		id:     p.ID,
		shell:  shellPath,
		cwd:    p.Cwd,
		agent:  p.Agent,
		cmd:    cmd,
		ptmx:   ptmx,
		onData: p.OnData,
		onExit: p.OnExit,
		onEnd:  p.OnEnd,
		done:   make(chan struct{}),
	}, nil
}

var sighupOnce sync.Once

func handleIgnoredSighup() {
	sighupOnce.Do(func() {
		if signal.Ignored(syscall.SIGHUP) {
			signal.Notify(make(chan os.Signal, 1), syscall.SIGHUP)
		}
	})
}

// readLoop is the one reader goroutine: it feeds onData per chunk and ends on a read error or when
// a closer closes the master.
func (s *Session) readLoop() {
	var (
		code    int
		waitErr error
	)
	exited := make(chan struct{})
	readDone := make(chan struct{})
	go func() {
		code, waitErr = waitExitCode(s.cmd)
		close(exited)
	}()
	go func() {
		select {
		case <-readDone:
		case <-exited:
			t := time.NewTimer(exitDrain)
			defer t.Stop()
			select {
			case <-readDone:
			case <-t.C:
				_ = s.ptmx.Close()
			}
		}
	}()

	buf := make([]byte, readBufSize)
	for {
		n, err := s.ptmx.Read(buf)
		if n > 0 {
			data := make([]byte, n)
			copy(data, buf[:n])
			s.onData(data)
		}
		if err != nil {
			break
		}
	}

	close(readDone)
	<-exited

	s.mu.Lock()
	s.closed = true
	cause := s.cause
	s.mu.Unlock()

	_ = s.ptmx.Close()
	if s.onEnd != nil {
		s.onEnd(code, cause)
	}
	s.onExit(code, waitErr)
	// Unregister before done: callers expect the session gone once closeFor returns.
	s.unregister()
	close(s.done)
}

func waitExitCode(cmd *exec.Cmd) (int, error) {
	err := cmd.Wait()
	if err == nil {
		return 0, nil
	}
	var exitErr *exec.ExitError
	if errors.As(err, &exitErr) {
		return exitErr.ExitCode(), nil
	}
	return -1, err
}

// Write sends b to the pty master; a no-op once closed, since a keystroke can race a shell exit.
func (s *Session) Write(b []byte) error {
	s.mu.Lock()
	closed := s.closed
	s.mu.Unlock()
	if closed {
		return nil
	}
	_, err := s.ptmx.Write(b)
	return err
}

// Resize applies cols/rows via TIOCSWINSZ; a no-op once closed, like Write.
func (s *Session) Resize(cols, rows uint16) error {
	s.mu.Lock()
	closed := s.closed
	s.mu.Unlock()
	if closed {
		return nil
	}
	return setWinsize(s.ptmx, &pty.Winsize{Rows: rows, Cols: cols})
}

// Close is idempotent: SIGHUP the process group (jobs outside it are not signalled), wait
// closeGracePeriod, SIGKILL, wait closeKillWait, close the master, wait once more, then log and
// give up. Closing the fd first would race the reader into a use-after-close.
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

	pid := s.cmd.Process.Pid
	_ = syscall.Kill(-pid, syscall.SIGHUP)

	select {
	case <-s.done:
		return
	case <-time.After(closeGracePeriod):
	}

	_ = syscall.Kill(-pid, syscall.SIGKILL)

	select {
	case <-s.done:
		return
	case <-time.After(closeKillWait):
	}

	// Still not done: the shell survived SIGKILL or readLoop is stuck. The master is non-blocking
	// and netpoller-registered, so Close interrupts a pending Read; this wait bounds the rest: a
	// logged leak of one goroutine beats hanging every Close caller.
	_ = s.ptmx.Close()

	select {
	case <-s.done:
	case <-time.After(closeKillWait):
		slog.Warn("terminal: session did not exit after SIGKILL and ptmx close",
			"scope", "terminal", "id", s.id, "pid", pid)
	}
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
	Env []string
	// Agent marks a Claude Code launch, counted by AgentSessions and OnChange.
	Agent bool
	// Script marks a script run's session, counted as Scripts in metrics.
	Script bool
	// OnData runs on the reader goroutine per chunk; never concurrently with itself or after
	// OnExit.
	OnData func([]byte)
	// OnExit runs exactly once, on the reader goroutine.
	OnExit func(code int, err error)
	OnEnd  func(code int, cause CloseCause)
	// out is the output pump Open tracks under the registering lock.
	out *outputCoalescer
}

// AgentSession is one live Claude Code launch, wire-agnostic.
type AgentSession struct {
	ID  string
	Cwd string
}

type Registry struct {
	mu       sync.Mutex
	sessions map[string]*Session
	byWindow map[string]map[string]struct{}
	// outs is the live output pump per session opened via OpenWithCoalescedOutput.
	outs map[string]*outputCoalescer
	// closed is set by CloseAll; pending maps a reserved id to its window while spawning; doomed
	// marks those whose window closed meanwhile.
	closed  bool
	pending map[string]string
	doomed  map[string]struct{}
	spawn   func(OpenParams) (*Session, error)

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
	return &Registry{
		sessions: map[string]*Session{},
		byWindow: map[string]map[string]struct{}{},
		outs:     map[string]*outputCoalescer{},
		pending:  map[string]string{},
		doomed:   map[string]struct{}{},
		spawn:    newSession,
	}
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
	switch {
	case p.Agent:
		untrack = procroots.Agents.Track(sess.PID())
	case p.Script:
		untrack = procroots.Scripts.Track(sess.PID())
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
