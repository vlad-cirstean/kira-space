// Package preconnect owns every child process spawned for the user: a pre-connect command, then a
// watched sidecar once armed.
package preconnect

import (
	"context"
	"errors"
	"fmt"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door/out"
	"io"
	"log/slog"
	"net"
	"os"
	"os/exec"
	"strings"
	"sync"
	"syscall"
	"time"

	"github.com/kirathecat/kira-studio/internal/drainread"
	"github.com/kirathecat/kira-studio/internal/notify"
)

// Kind values are the Start discriminant.
const (
	KindOneShot = "oneshot"
	KindSidecar = "sidecar"
)

// ReadyCheck makes Start wait for real readiness, not settleWindow: Check returns nil once Addr
// accepts connections.
type ReadyCheck struct {
	Addr  string
	Check func(context.Context) error
}

// DialReady returns a ReadyCheck that succeeds once a TCP dial to addr connects.
func DialReady(addr string) *ReadyCheck {
	return &ReadyCheck{Addr: addr, Check: func(ctx context.Context) error {
		d := net.Dialer{Timeout: 300 * time.Millisecond}
		conn, err := d.DialContext(ctx, "tcp", addr)
		if err != nil {
			return err
		}
		return conn.Close()
	}}
}

// Start is resolved once the script is judged ready.
type Start struct {
	Kind string
}

// Exit is what OnExit delivers.
type Exit struct {
	ConnectionID string
	Code         *int   // nil when the process was killed by a signal (or its exit status is unknown)
	Signal       string // "" when it exited normally; otherwise a Node-style name (signal.go)
	LastStderr   *string
}

// settleWindow and killGrace are vars so tests lower them instead of each costing 2s.
var (
	settleWindow = 2 * time.Second
	killGrace    = 2 * time.Second
	// stderrDrain is the wait for stderr bytes after the leader exits; a group member holding the
	// pipe would stall it.
	stderrDrain = 200 * time.Millisecond
	// groupPoll is how often a reaped leader's group is probed for surviving members.
	groupPoll = 50 * time.Millisecond
	// readyTimeout bounds the wait for a ReadyCheck; probeInterval spaces its attempts.
	readyTimeout  = 60 * time.Second
	probeInterval = 100 * time.Millisecond
)

// killSignal is syscall.Kill behind a var so a test can see killEntry signal an already-dead entry.
var killSignal = syscall.Kill

// outcome is the classified result of cmd.Wait().
type outcome struct {
	code   *int
	signal string
}

// entry tracks one spawned process; it enters Supervisor.entries only once settled as a sidecar.
type entry struct {
	pid    int
	exited chan struct{} // closed exactly once, after the exit is fully classified
	// groupGone closes once the leader exited and no member remains; a pgid cannot be recycled
	// while a member lives.
	groupGone chan struct{}

	stderr     *drainread.Reader
	readerDone chan struct{} // closed when the stderr reader has stopped

	tailMu sync.Mutex
	tail   tailTracker

	mu      sync.Mutex
	armed   bool
	killing bool
	dead    *Exit // set if the process exited before Arm consumed it
}

type stderrWriter struct{ e *entry }

func (w stderrWriter) Write(p []byte) (int, error) {
	w.e.pushStderr(string(p))
	return len(p), nil
}

func (e *entry) pushStderr(chunk string) {
	e.tailMu.Lock()
	e.tail.push(chunk)
	e.tailMu.Unlock()
}

func (e *entry) lastStderr() *string {
	e.tailMu.Lock()
	v := e.tail.value()
	e.tailMu.Unlock()
	if v == "" {
		return nil
	}
	return &v
}

// Supervisor tracks and kills spawned pre-connect processes.
type Supervisor struct {
	mu      sync.Mutex
	entries map[string]*entry
	exits   notify.Emitter[Exit]
	// procs counts the children in the app's metrics.
	procs out.Processes
}

// New takes where to report each child process; nil reports nowhere.
func New(procs out.Processes) *Supervisor {
	return &Supervisor{entries: make(map[string]*entry), procs: procs}
}

// OnExit registers fn for every exit after arming (or found dead-on-arm); returns an unsubscribe
// func.
func (s *Supervisor) OnExit(fn func(Exit)) (unsubscribe func()) {
	return s.exits.Subscribe(fn)
}

// Start kills anything tracked for connectionID, spawns command and returns once ready. It errors
// on a non-zero exit, signal death, spawn failure in the settle window or ctx cancel, naming the
// code or signal and last stderr line. ctx lets a racing Disconnect/Remove abort a script not yet
// in s.entries. ready, if non-nil, replaces the settle window: sidecar once Check succeeds while
// alive, failure after readyTimeout.
func (s *Supervisor) Start(ctx context.Context, connectionID, command string, ready *ReadyCheck, delay time.Duration) (Start, error) {
	s.mu.Lock()
	existing := s.entries[connectionID]
	s.mu.Unlock()
	if existing != nil {
		s.killEntry(connectionID, existing)
	}

	e, outcomeCh, err := s.spawn(connectionID, command)
	if err != nil {
		return Start{}, err
	}

	w := &startWait{delayDone: delay <= 0}
	defer w.stop()
	var settleC <-chan time.Time
	var readyCh chan struct{}
	if !w.delayDone {
		w.delayTimer = time.NewTimer(delay)
	}
	if ready == nil {
		w.settleTimer = time.NewTimer(settleWindow)
		settleC = w.settleTimer.C
	} else {
		readyCh = make(chan struct{}, 1)
		probeCtx, stopProbe := context.WithCancel(ctx)
		defer stopProbe()
		go probeLoop(probeCtx, ready, readyCh)
		if w.delayDone {
			w.armTimeout()
		}
	}
	var delayC <-chan time.Time
	if w.delayTimer != nil {
		delayC = w.delayTimer.C
	}

	sidecar := func() (Start, error) {
		s.mu.Lock()
		s.entries[connectionID] = e
		s.mu.Unlock()
		go s.awaitExit(connectionID, e, outcomeCh)
		return Start{Kind: KindSidecar}, nil
	}
	readyNow := func() (Start, error) {
		select {
		case out := <-outcomeCh:
			return s.finishExit(connectionID, e, out)
		default:
		}
		return sidecar()
	}

	outC := (<-chan outcome)(outcomeCh)
	for {
		select {
		case <-ctx.Done():
			// Not yet in s.entries: killEntry works on e directly, bounding promptly.
			s.killEntry(connectionID, e)
			return Start{}, fmt.Errorf("Pre-connect script cancelled: %w", ctx.Err())

		case out := <-outC:
			if w.delayDone || out.signal != "" || out.code == nil || *out.code != 0 {
				return s.finishExit(connectionID, e, out)
			}
			// Exit 0 inside the delay: a backgrounded tunnel may still be starting, so wait out the
			// delay, then classify.
			w.held = &out
			outC = nil

		case <-delayC:
			w.delayDone = true
			switch {
			case w.held != nil:
				return s.finishExit(connectionID, e, *w.held)
			case ready == nil && w.settled:
				return sidecar()
			case ready != nil && w.probed:
				return readyNow()
			case ready != nil:
				w.armTimeout()
			}

		case <-settleC:
			w.settled = true
			if w.delayDone {
				return sidecar()
			}

		case <-readyCh:
			w.probed = true
			if w.delayDone {
				return readyNow()
			}

		case <-w.timeoutC():
			e.drainStderr()
			s.killEntry(connectionID, e)
			return Start{}, fmt.Errorf("Pre-connect script not ready after %s: nothing accepting connections on %s%s",
				readyTimeout, ready.Addr, stderrSuffix(e.lastStderr()))
		}
	}
}

// startWait is Start's wait state: which of delay, settle window and readiness probe fired, plus a
// held exit-0 outcome.
type startWait struct {
	delayDone, settled, probed bool
	held                       *outcome
	delayTimer, settleTimer    *time.Timer
	timeoutTimer               *time.Timer
}

// armTimeout starts the readiness timeout from delay end, so a long delay never trips it.
func (w *startWait) armTimeout() { w.timeoutTimer = time.NewTimer(readyTimeout) }

// timeoutC is nil (blocks in select) until armTimeout runs.
func (w *startWait) timeoutC() <-chan time.Time {
	if w.timeoutTimer == nil {
		return nil
	}
	return w.timeoutTimer.C
}

func (w *startWait) stop() {
	for _, t := range []*time.Timer{w.delayTimer, w.settleTimer, w.timeoutTimer} {
		if t != nil {
			t.Stop()
		}
	}
}

// spawn starts command in its own process group; returns its entry and the exit-outcome channel.
func (s *Supervisor) spawn(connectionID, command string) (*entry, chan outcome, error) {
	dir, err := os.UserHomeDir()
	if err != nil {
		return nil, nil, fmt.Errorf("Pre-connect script could not start: %w", err)
	}

	e := &entry{exited: make(chan struct{}), groupGone: make(chan struct{}), readerDone: make(chan struct{})}

	// Own pipe, not io.Writer on cmd.Stderr: an *os.File spawns no copy goroutine, so Wait returns
	// at shell exit.
	stderrR, stderrW, err := os.Pipe()
	if err != nil {
		return nil, nil, fmt.Errorf("Pre-connect script could not start: %w", err)
	}

	cmd := exec.Command("/bin/sh", "-c", command)
	cmd.Dir = dir
	cmd.Stdout = nil // /dev/null, not a pipe nobody reads; stricter than the TS original
	cmd.SysProcAttr = &syscall.SysProcAttr{Setpgid: true}
	cmd.Env = withAugmentedPath(os.Environ())
	cmd.Stderr = stderrW

	if err := cmd.Start(); err != nil {
		_ = stderrW.Close()
		_ = stderrR.Close()
		slog.Error("preconnect failed to spawn", "scope", "preconnect", "connectionId", connectionID, "err", err)
		return nil, nil, fmt.Errorf("Pre-connect script could not start: %s", err)
	}
	_ = stderrW.Close()
	e.pid = cmd.Process.Pid
	s.track(e.pid, true)

	e.stderr = drainread.New(stderrR, func() { _ = stderrR.SetReadDeadline(time.Now()) })
	go func() {
		defer close(e.readerDone)
		defer stderrR.Close()
		_, _ = io.Copy(stderrWriter{e: e}, e.stderr)
	}()

	outcomeCh := make(chan outcome, 1)
	go func() {
		out := classifyExit(cmd.Wait())
		s.track(e.pid, false)
		if syscall.Kill(-e.pid, 0) == syscall.ESRCH {
			close(e.groupGone)
		} else {
			go e.watchGroup()
		}
		outcomeCh <- out
		close(e.exited)
	}()
	return e, outcomeCh, nil
}

func (s *Supervisor) track(pid int, alive bool) {
	if s.procs != nil {
		s.procs.Track(door.Process{Pid: pid, Alive: alive})
	}
}

// finishExit classifies a script that exited before it was ready.
func (s *Supervisor) finishExit(connectionID string, e *entry, out outcome) (Start, error) {
	if out.signal == "" && out.code != nil && *out.code == 0 {
		slog.Info("preconnect one-shot exited 0", "scope", "preconnect", "connectionId", connectionID)
		// A background child left in the group (`kubectl port-forward ... & sleep 1`) stays tracked
		// for Stop.
		if !e.groupDead() {
			s.mu.Lock()
			s.entries[connectionID] = e
			s.mu.Unlock()
		}
		return Start{Kind: KindOneShot}, nil
	}
	e.drainStderr()
	s.killEntry(connectionID, e)
	return Start{}, fmt.Errorf("Pre-connect script failed %s", exitDetail(out, e.lastStderr()))
}

// probeLoop signals ch once Check succeeds, retrying every probeInterval until ctx ends.
func probeLoop(ctx context.Context, ready *ReadyCheck, ch chan<- struct{}) {
	for {
		if ready.Check(ctx) == nil {
			ch <- struct{}{}
			return
		}
		select {
		case <-ctx.Done():
			return
		case <-time.After(probeInterval):
		}
	}
}

func stderrSuffix(tail *string) string {
	if tail == nil || *tail == "" {
		return ""
	}
	return ": " + *tail
}

// awaitExit blocks for a settled sidecar's real exit and routes it through the killing/armed/dead
// test.
func (s *Supervisor) awaitExit(connectionID string, e *entry, outcomeCh chan outcome) {
	out := <-outcomeCh
	e.drainStderr()

	e.mu.Lock()
	wasKilling := e.killing
	armed := e.armed
	e.mu.Unlock()

	// A kill this supervisor initiated (Stop/Start superseding an entry) stays silent: killEntry
	// removes it.
	if wasKilling {
		return
	}

	exit := Exit{ConnectionID: connectionID, Code: out.code, Signal: out.signal, LastStderr: e.lastStderr()}

	if armed {
		s.exits.Emit(exit)
		// The leader is gone, so the connection is down; reap any group member left behind.
		s.killEntry(connectionID, e)
		return
	}

	// Died between Start resolving and Arm: Arm reports it.
	e.mu.Lock()
	e.dead = &exit
	e.mu.Unlock()
}

// Arm marks connectionID's sidecar armed: any exit now fires OnExit, synchronously if it already
// died.
func (s *Supervisor) Arm(connectionID string) {
	s.mu.Lock()
	e, ok := s.entries[connectionID]
	s.mu.Unlock()
	if !ok {
		return
	}

	e.mu.Lock()
	dead := e.dead
	if dead == nil {
		e.armed = true
	}
	e.mu.Unlock()

	if dead == nil {
		return
	}
	s.mu.Lock()
	if s.entries[connectionID] == e {
		delete(s.entries, connectionID)
	}
	s.mu.Unlock()
	s.exits.Emit(*dead)
	go s.killEntry(connectionID, e)
}

// Stop kills the process tracked for connectionID, if any; idempotent, self-inflicted kills never
// fire OnExit.
func (s *Supervisor) Stop(connectionID string) {
	s.mu.Lock()
	e, ok := s.entries[connectionID]
	s.mu.Unlock()
	if !ok {
		return
	}
	s.killEntry(connectionID, e)
}

// StopAll kills every tracked process concurrently and waits for all to exit.
func (s *Supervisor) StopAll() {
	s.mu.Lock()
	entries := make(map[string]*entry, len(s.entries))
	for connectionID, e := range s.entries {
		entries[connectionID] = e
	}
	s.mu.Unlock()

	var wg sync.WaitGroup
	for connectionID, e := range entries {
		wg.Add(1)
		go func(connectionID string, e *entry) {
			defer wg.Done()
			s.killEntry(connectionID, e)
		}(connectionID, e)
	}
	wg.Wait()
}

// killEntry sends SIGTERM to the group, SIGKILL after killGrace, waits (bounded) for it to empty,
// removes the entry. Signalling -pid is safe only while a member lives (a reaped leader's pid can
// be recycled): groupGone closes then and skips every signal. A descendant that left the group
// (setsid) is unreachable: give up after killGrace and log rather than block.
func (s *Supervisor) killEntry(connectionID string, e *entry) {
	e.mu.Lock()
	e.killing = true
	e.mu.Unlock()

	if !e.groupDead() {
		_ = killSignal(-e.pid, syscall.SIGTERM)

		giveUp := make(chan struct{})
		escalate := time.AfterFunc(killGrace, func() {
			if e.groupDead() {
				return // emptied between the SIGTERM above and this timer firing.
			}
			_ = killSignal(-e.pid, syscall.SIGKILL)
			time.AfterFunc(killGrace, func() { close(giveUp) })
		})

		select {
		case <-e.groupGone:
		case <-giveUp:
			slog.Warn("preconnect process did not exit after SIGKILL, giving up", "scope", "preconnect", "connectionId", connectionID, "pid", e.pid, "grace", killGrace)
		}
		escalate.Stop()
	}

	s.mu.Lock()
	if s.entries[connectionID] == e {
		delete(s.entries, connectionID)
	}
	s.mu.Unlock()
}

// drainStderr picks up stderr buffered after the leader exits, bounded in case a surviving member
// holds the pipe open.
func (e *entry) drainStderr() {
	e.stderr.Expire(stderrDrain)
	<-e.readerDone
}

func (e *entry) groupDead() bool {
	select {
	case <-e.groupGone:
		return true
	default:
		return false
	}
}

// watchGroup closes groupGone once the reaped leader's group has no members.
func (e *entry) watchGroup() {
	for syscall.Kill(-e.pid, 0) != syscall.ESRCH {
		time.Sleep(groupPoll)
	}
	close(e.groupGone)
}

// classifyExit turns cmd.Wait()'s error into an outcome: nil code and signal is unclassifiable,
// else exit or kill.
func classifyExit(err error) outcome {
	if err == nil {
		zero := 0
		return outcome{code: &zero}
	}
	var exitErr *exec.ExitError
	if errors.As(err, &exitErr) {
		if ws, ok := exitErr.Sys().(syscall.WaitStatus); ok {
			if ws.Signaled() {
				return outcome{signal: signalName(ws.Signal())}
			}
			code := ws.ExitStatus()
			return outcome{code: &code}
		}
		code := exitErr.ExitCode()
		return outcome{code: &code}
	}
	// cmd.Wait() returning a non-ExitError (never started) has no exit code or signal.
	return outcome{}
}

// exitDetail formats the exit detail plus stderr tail.
func exitDetail(out outcome, tail *string) string {
	var detail string
	switch {
	case out.signal != "":
		detail = fmt.Sprintf("(signal %s)", out.signal)
	case out.code != nil:
		detail = fmt.Sprintf("(exit %d)", *out.code)
	default:
		detail = "(exit unknown)"
	}
	if tail != nil && *tail != "" {
		detail += ": " + *tail
	}
	return detail
}

// withAugmentedPath replaces the PATH= entry (never adding a second) with itself plus fallback
// locations.
func withAugmentedPath(env []string) []string {
	const fallback = "/usr/local/bin:/opt/homebrew/bin"
	out := make([]string, 0, len(env)+1)
	found := false
	for _, kv := range env {
		if strings.HasPrefix(kv, "PATH=") {
			// A leading empty PATH element is `.` to /bin/sh, so never emit one: a file dropped in
			// the home cmd.Dir would run first.
			if existing := strings.TrimPrefix(kv, "PATH="); existing != "" {
				out = append(out, kv+":"+fallback)
			} else {
				out = append(out, "PATH="+fallback)
			}
			found = true
			continue
		}
		out = append(out, kv)
	}
	if !found {
		out = append(out, "PATH="+fallback)
	}
	return out
}
