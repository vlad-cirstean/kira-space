package wireapp

import (
	"context"
	"database/sql"
	"encoding/json"
	"io/fs"
	"os"
	"path/filepath"
	"regexp"
	"strconv"
	"strings"
	"syscall"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/internal/sqlitex"
)

// bootTimeout bounds how long the backend may take to ask for its first window.
const bootTimeout = time.Minute

var dbMcpPortRe = regexp.MustCompile(`:(\d+)/mcp`)

// boot starts the backend and returns once it serves and has a window.
func (a *App) boot(restarted bool) {
	a.t.Helper()
	p := a.spawn(restarted)
	// The empty backend opens no window and answers nothing.
	if a.backend.kind == backendEmpty {
		return
	}
	select {
	case <-p.firstWindow:
	case <-p.exited:
		a.t.FailNow() // the exit watcher has said why
	case <-time.After(bootTimeout):
		a.stuck(p, "the backend opened no window")
		a.t.FailNow()
	}
	a.barrier(p)
	var settings json.RawMessage
	if err := a.Call(context.Background(), "SettingsService.GetAll", nil, &settings); err != nil {
		a.t.Fatalf("first call: %v\n%s", err, tail(p.stderr))
	}
}

// Quit is the user quitting the app: the quit request, the flush acknowledgements, "keep running"
// if live work raises the quit prompt, and an exit with code 0.
func (a *App) Quit(t testing.TB) {
	t.Helper()
	p := a.current()
	if p == nil {
		return
	}
	a.requestQuit(t, p)
	guard := time.AfterFunc(exitTimeout, func() { a.stuck(p, "the backend did not quit") })
	defer guard.Stop()
	tick := time.NewTicker(50 * time.Millisecond)
	defer tick.Stop()
	for running := true; running; {
		select {
		case <-p.exited:
			running = false
		case <-tick.C:
			var status struct {
				Asking bool `json:"asking"`
			}
			var raw json.RawMessage
			// Fails once the backend is shutting down, which is the point.
			if p.conn.Call(context.Background(), "LifecycleService.QuitStatus", nil, &raw) != nil ||
				json.Unmarshal(raw, &status) != nil || !status.Asking {
				continue
			}
			_ = p.conn.Call(context.Background(), "LifecycleService.ConfirmQuit", []any{map[string]string{"work": "keep"}}, nil)
		}
	}
	guard.Stop()
	a.finishExit(t, p)
}

// RequestQuit sends the quit request and nothing else, for tests of the quit prompt; answer it
// with calls, then WaitExit.
func (a *App) RequestQuit(t testing.TB) {
	t.Helper()
	p := a.current()
	if p == nil {
		t.Fatal(ErrNoBackend)
	}
	a.requestQuit(t, p)
}

func (a *App) requestQuit(t testing.TB, p *process) {
	t.Helper()
	a.expectEnd(p)
	if err := p.conn.Quit(); err != nil {
		t.Fatalf("quit: %v", err)
	}
}

// WaitExit waits for the exit a quit ends in and checks its code.
func (a *App) WaitExit(t testing.TB) {
	t.Helper()
	p := a.current()
	if p == nil {
		t.Fatal(ErrNoBackend)
	}
	a.finishExit(t, p)
}

func (a *App) finishExit(t testing.TB, p *process) {
	t.Helper()
	a.waitExit(p)
	a.forget(p)
	if p.code != 0 {
		t.Errorf("backend quit with code %d: %v\n%s", p.code, p.waitErr, tail(p.stderr))
	}
}

func (a *App) forget(p *process) {
	a.mu.Lock()
	defer a.mu.Unlock()
	if a.cur == p {
		a.cur = nil
	}
}

// Restart quits and starts a new backend on the same home; streams die with the old one.
func (a *App) Restart() {
	a.t.Helper()
	a.RestartAfter(nil)
}

// RestartAfter is Restart running between on the closed database before anything boots on it.
func (a *App) RestartAfter(between func(*sql.DB)) {
	a.t.Helper()
	a.keepDbMcpPort()
	a.Quit(a.t)
	if between != nil {
		db := a.openDB(a.t, sqlitex.Open)
		between(db)
		if err := db.Close(); err != nil {
			a.t.Fatal(err)
		}
	}
	a.relaunch()
}

// relaunch starts the app anew: no window, no shortcut.
func (a *App) relaunch() {
	a.t.Helper()
	a.WindowMgr.reset()
	a.Shortcuts.Reset()
	a.boot(false)
}

// keepDbMcpPort makes the next start listen where this one did, so client sessions reconnect.
func (a *App) keepDbMcpPort() {
	var raw json.RawMessage
	if a.backend.kind == backendEmpty || a.Call(context.Background(), "DbMcpService.Status", nil, &raw) != nil {
		return
	}
	var status struct {
		Command string `json:"command"`
	}
	if json.Unmarshal(raw, &status) != nil {
		return
	}
	if m := dbMcpPortRe.FindStringSubmatch(status.Command); m != nil {
		a.doc.DbMcp.Port, _ = strconv.Atoi(m[1])
	}
}

// Kill is the backend dying: SIGKILL to it alone, so its children live on.
func (a *App) Kill(t testing.TB) {
	t.Helper()
	p := a.current()
	if p == nil {
		t.Fatal(ErrNoBackend)
	}
	a.expectEnd(p)
	if err := syscall.Kill(p.pid, syscall.SIGKILL); err != nil {
		t.Fatalf("kill: %v", err)
	}
	a.waitExit(p)
	a.forget(p)
}

// KillDuring runs call and kills the backend once call's first request left, then returns what
// call returned.
func (a *App) KillDuring(t testing.TB, call func() error) error {
	t.Helper()
	sent := make(chan struct{})
	a.mu.Lock()
	a.onCall = func() { close(sent) }
	a.mu.Unlock()
	done := make(chan error, 1)
	go func() { done <- call() }()
	select {
	case <-sent:
	case err := <-done:
		t.Fatalf("KillDuring: the call returned %v without sending a request", err)
	}
	a.Kill(t)
	return <-done
}

// Revive starts a backend in place of a killed one, as the shell does: popups closed, the other
// windows kept and reported again.
func (a *App) Revive() {
	a.t.Helper()
	if a.current() != nil {
		a.t.Fatal("wireapp: Revive with a backend running")
	}
	a.WindowMgr.dropPopups()
	a.Shortcuts.Reset()
	a.boot(true)
}

// Snapshot is a byte copy of the app home (database, WAL, shm, config files) at one moment.
type Snapshot struct{ files map[string][]byte }

// Snapshot copies every file under SpaceHome while the backend runs: what a SIGKILL leaves, with
// no checkpoint.
func (a *App) Snapshot() *Snapshot {
	a.t.Helper()
	s := &Snapshot{files: map[string][]byte{}}
	err := filepath.WalkDir(a.SpaceHome, func(p string, d fs.DirEntry, err error) error {
		if err != nil || d.IsDir() || !d.Type().IsRegular() {
			return err
		}
		b, err := os.ReadFile(p)
		if err != nil {
			return err
		}
		rel, _ := filepath.Rel(a.SpaceHome, p)
		s.files[rel] = b
		return nil
	})
	if err != nil {
		a.t.Fatalf("snapshot: %v", err)
	}
	return s
}

// CrashTo kills the backend and restores s as a SIGKILL at that moment leaves it: later writes
// are lost and SQLite recovers from the main file plus WAL. Then the app starts anew.
func (a *App) CrashTo(s *Snapshot) {
	a.t.Helper()
	a.Kill(a.t)
	if err := os.RemoveAll(a.SpaceHome); err != nil {
		a.t.Fatalf("crash: %v", err)
	}
	for rel, b := range s.files {
		p := filepath.Join(a.SpaceHome, rel)
		if err := os.MkdirAll(filepath.Dir(p), 0o755); err != nil {
			a.t.Fatal(err)
		}
		if err := os.WriteFile(p, b, 0o644); err != nil {
			a.t.Fatal(err)
		}
	}
	a.relaunch()
}

// Has reports whether the snapshot holds a non-empty file whose path ends in suffix.
func (s *Snapshot) Has(suffix string) bool {
	for rel, b := range s.files {
		if len(b) > 0 && strings.HasSuffix(rel, suffix) {
			return true
		}
	}
	return false
}

// end is the test's cleanup.
func (a *App) end() {
	a.Quit(a.t)
	a.killAll()
	dirs, _ := os.ReadDir(filepath.Join(a.Root, "runner"))
	for _, d := range dirs {
		rig.KillDaemon(filepath.Join(a.Root, "runner", d.Name()))
	}
	rig.KillDaemon(filepath.Join(a.Root, "host-runner"))
	a.watchers.Wait()
	a.tasks.Wait()
	if !a.t.Failed() {
		return
	}
	a.mu.Lock()
	var last string
	if n := len(a.procs); n > 0 {
		last = a.procs[n-1].stderr
	}
	a.mu.Unlock()
	a.t.Logf("backend stderr (last 100 lines):\n%s\napp log errors:\n%s", tail(last), a.logErrors())
}
