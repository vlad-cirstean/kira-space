// Package wireapp runs a flow test against a backend process over the sidecar protocol, playing
// the desktop shell: it opens and closes windows, answers host calls with fakes, acknowledges the
// flush before a close or quit, and can quit, restart, kill and revive the backend. It imports no
// package of the app under test.
//
//	func TestMain(m *testing.M) { os.Exit(rig.Main(m)) }
//
//	func TestSomething(t *testing.T) {
//		app := wireapp.New(t)
//		repo := app.NewRepo("proj")
//		...
//		app.Restart()
//	}
//
// KIRA_TEST_BACKEND picks the backend; see EnvBackend.
package wireapp

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"io"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp/testopts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/api"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
	"github.com/kirathecat/kira-studio/internal/appevent"
	"github.com/kirathecat/kira-studio/internal/flowtest"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/sidecar"
	"github.com/kirathecat/kira-studio/internal/sidecar/client"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// callTimeout is the limit of every call; past it the backend prints its goroutines and the test
// fails.
const callTimeout = 2 * time.Minute

const (
	flushedMethod       = "LifecycleService.Flushed"
	windowFlushedMethod = "LifecycleService.WindowFlushed"
)

// ErrNoBackend is what a call gets between Kill or Quit and the next start.
var ErrNoBackend = errors.New("wireapp: no backend is running")

// Event, Events are flowtest's; Data holds a json.RawMessage.
type (
	Event  = flowtest.Event
	Events = flowtest.Events
)

// App is one backend and the shell that drives it.
type App struct {
	// Dirs holds Root, Home, SpaceHome, Work, BinDir and FakeDir.
	*rig.Dirs

	// W has the bound services; they call whichever backend is running.
	W *api.Services

	Events         *Events
	Browser        *rig.Browser
	FileOpener     *rig.FileOpener
	ImageClipboard *rig.ImageClipboard
	Dialogs        *rig.Dialogs
	Clipboard      *rig.Clipboard
	Shortcuts      *rig.Shortcuts
	Notifications  *Notifications
	WindowMgr      *WindowManager
	// Focus is the window raises and focus state.
	Focus *Focus
	// Editor, KeepAwake, McpInstaller and OSAuth answer the seams the document turns on;
	// ImageClipboard above answers its own.
	Editor       *Editor
	KeepAwake    *rig.KeepAwakeDriver
	McpInstaller *McpInstaller
	OSAuth       *OSAuth
	// Test calls the service only a test build binds; it survives a restart, as W does.
	Test *api.Test

	t       *testing.T
	backend backend

	fakes
	noSecretStore bool
	doc           testopts.Document
	extraEnv      map[string]string
	editDocument  func([]byte) []byte

	mu         sync.Mutex
	cur        *process
	procs      []*process
	generation int
	handlers   map[string]HostHandler
	// onCall runs once the request killID, the first one since it was set, was written.
	onCall    func()
	killID    uint64
	holdFlush int

	watchers sync.WaitGroup
	// tasks are the shell's own goroutines: flush acknowledgements and close handshakes.
	tasks sync.WaitGroup
}

// New starts a backend on a fresh home, reports its first window open and focused and has a first
// call answered. Cleanup quits it and removes everything.
func New(t *testing.T, opts ...Opt) *App {
	t.Helper()
	a := newApp(t, opts)
	a.boot(false)
	return a
}

// newApp is New before the backend starts.
func newApp(t *testing.T, opts []Opt) *App {
	t.Helper()
	testx.SkipWithoutGit(t)
	s := settings{doc: testopts.Default(), handles: map[string]HostHandler{}, env: map[string]string{}}
	for _, opt := range opts {
		opt(&s)
	}
	runnerBin := ""
	if s.runner {
		runnerBin = rig.BuildRunner(t, os.Getenv(EnvBackend) == backendReference)
	}
	d := rig.NewHome(t, s.home)
	for _, prepare := range s.prepare {
		prepare(d)
	}
	s.fill(t, d, runnerBin)
	dirs := []string{s.doc.Sandbox.Dir}
	if in := s.doc.Runner.StandIn; in != nil {
		dirs = append(dirs, in.State, in.Work)
	}
	for _, dir := range dirs {
		if err := os.MkdirAll(dir, 0o755); err != nil {
			t.Fatal(err)
		}
	}
	a := &App{
		Dirs: d, t: t, doc: s.doc, handlers: s.handles, extraEnv: s.env, editDocument: s.editDocument,
		noSecretStore: s.doc.Secrets == testopts.SecretsUnavailable,
		Events:        flowtest.NewEvents(), Browser: &rig.Browser{}, FileOpener: &rig.FileOpener{},
		ImageClipboard: &rig.ImageClipboard{}, Dialogs: &rig.Dialogs{}, Clipboard: &rig.Clipboard{},
		Shortcuts: &rig.Shortcuts{}, Notifications: &Notifications{}, fakes: s.fakes,
		Editor: &Editor{}, KeepAwake: &rig.KeepAwakeDriver{}, McpInstaller: &McpInstaller{}, OSAuth: &OSAuth{},
	}
	a.WindowMgr = newWindowManager(a)
	a.Focus = &Focus{a.WindowMgr}
	a.W = api.New(a)
	a.Test = a.W.Test
	a.backend = resolveBackend(t, d)
	a.writeScenario(fakeagent.Scenario{})
	t.Cleanup(a.end)
	return a
}

// Host answers one host call of the backend, replacing the built-in fake if it has one. A test
// seam the backend asks over the host lane is named test.<seam>.<operation>.
func (a *App) Host(method string, h HostHandler) {
	a.mu.Lock()
	defer a.mu.Unlock()
	a.handlers[method] = h
}

// Setenv sets a variable of the next backend start.
func (a *App) Setenv(name, value string) { a.extraEnv[name] = value }

// Unregister drops the test providers from the next start.
func (a *App) Unregister() { a.doc.Agents.Providers = nil }

func (a *App) current() *process {
	a.mu.Lock()
	defer a.mu.Unlock()
	if a.cur == nil || a.cur.conn == nil {
		return nil
	}
	return a.cur
}

// Call runs a bound method, "Service.Method", and decodes its result into result, which may be
// nil. A backend error is an *ipcerr.Error. It always goes to the running backend, so a client
// built on it survives a restart.
func (a *App) Call(ctx context.Context, method string, args []any, result any) error {
	if strings.HasPrefix(method, testseam.Service+".") {
		covered.Store(method, true)
	}
	p := a.current()
	if p == nil {
		return ErrNoBackend
	}
	guard := time.AfterFunc(callTimeout, func() { a.stuck(p, method+" was not answered in "+callTimeout.String()) })
	defer guard.Stop()
	err := p.conn.Call(ctx, method, args, result)
	if err == nil && method == "LifecycleService.CancelQuit" {
		// The backend stays: an exit from now on is a crash again.
		a.mu.Lock()
		p.expected = false
		a.mu.Unlock()
	}
	return err
}

// Broke implements api.Caller.
func (a *App) Broke(err error) {
	a.t.Helper()
	a.t.Fatal(err)
}

// Pid is the process id of the running backend, 0 without one.
func (a *App) Pid() int {
	p := a.current()
	if p == nil {
		return 0
	}
	return p.pid
}

// OpenStream opens a stream ("engine" or "gitgraph") on the running backend; it dies with it. The
// returned value is also an io.Closer.
func (a *App) OpenStream(name string) (sidecar.Stream, error) {
	p := a.current()
	if p == nil {
		return nil, ErrNoBackend
	}
	return p.conn.Open(name)
}

func (a *App) clientOptions(p *process, gen int) client.Options {
	return client.Options{
		Schema: api.SchemaHash,
		Event:  func(e client.Event) { a.event(gen, e) },
		Host: func(ctx context.Context, method string, args json.RawMessage) (any, error) {
			<-p.dialled
			return a.host(ctx, method, args)
		},
		Tap: a.tapping(),
	}
}

// event runs on the reading goroutine; events of an earlier backend are dropped.
func (a *App) event(gen int, e client.Event) {
	a.mu.Lock()
	stale := gen != a.generation
	a.mu.Unlock()
	if stale {
		return
	}
	if err := api.CheckEvent(e.Channel, e.Payload); err != nil {
		a.t.Errorf("event %s: %v", e.Channel, err)
	}
	data := e.Payload
	switch {
	case e.Focused:
		a.Events.EmitFocused(e.Channel, data)
	case e.Window != "":
		a.Events.EmitTo(e.Window, e.Channel, data)
	default:
		a.Events.Emit(e.Channel, data)
	}
	switch e.Channel {
	case appevent.ChannelFlushBeforeClose:
		a.ackFlush(flushedMethod, a.WindowMgr.Keys()...)
	case appevent.ChannelWindowFlushBeforeClose:
		a.ackFlush(windowFlushedMethod, e.Window)
	}
}

// HoldFlush stops the shell from acknowledging flushes until the returned release is called, as
// pages that never answer.
func (a *App) HoldFlush() (release func()) {
	a.mu.Lock()
	a.holdFlush++
	a.mu.Unlock()
	return sync.OnceFunc(func() {
		a.mu.Lock()
		a.holdFlush--
		a.mu.Unlock()
	})
}

func (a *App) ackFlush(method string, keys ...string) {
	a.mu.Lock()
	held, p := a.holdFlush > 0, a.cur
	a.mu.Unlock()
	if held || p == nil {
		return
	}
	a.tasks.Go(func() {
		for _, key := range keys {
			// A backend that quit on its flush timeout takes the answer with it.
			_ = a.Call(context.Background(), method, []any{map[string]string{"windowKey": key}}, nil)
		}
	})
}

// tapping is one connection's tap: it arms KillDuring and feeds the recorder, whose call ids are
// the connection's.
func (a *App) tapping() func(client.Dir, sidecar.Lane, uint64, []byte) {
	rec := newRecorder(a.Root)
	if rec == nil {
		return a.tap
	}
	return func(dir client.Dir, lane sidecar.Lane, id uint64, message []byte) {
		rec.tap(dir, lane, id, message)
		a.tap(dir, lane, id, message)
	}
}

// tap picks the request KillDuring waits for. It runs before the write, which sentTap sees.
func (a *App) tap(dir client.Dir, lane sidecar.Lane, id uint64, message []byte) {
	if dir != client.Out || lane != sidecar.LaneControl {
		return
	}
	var m sidecar.CallMessage
	if !bytes.HasPrefix(message, []byte(`{"t":"`+sidecar.TypeCall+`"`)) || json.Unmarshal(message, &m) != nil {
		return
	}
	// The shell's own flush answers are nobody's request.
	if m.Method == flushedMethod || m.Method == windowFlushedMethod {
		return
	}
	a.mu.Lock()
	defer a.mu.Unlock()
	if a.onCall != nil && a.killID == 0 {
		a.killID = id
	}
}

// sentTap is a backend's input. The client's writer gives it one whole frame per Write.
type sentTap struct {
	io.WriteCloser
	a *App
}

func (s sentTap) Write(frame []byte) (int, error) {
	n, err := s.WriteCloser.Write(frame)
	if err == nil {
		s.a.sent(frame)
	}
	return n, err
}

// sent runs onCall after the last frame of the picked request left.
func (a *App) sent(frame []byte) {
	a.mu.Lock()
	id := a.killID
	a.mu.Unlock()
	if id == 0 {
		return
	}
	f, err := sidecar.ReadFrame(bytes.NewReader(frame))
	if err != nil || f.Lane != sidecar.LaneControl || f.ID != id || f.More {
		return
	}
	a.mu.Lock()
	hook := a.onCall
	a.onCall, a.killID = nil, 0
	a.mu.Unlock()
	if hook != nil {
		hook()
	}
}

func (a *App) scenarioPath() string { return filepath.Join(a.FakeDir, "scenario.json") }

func (a *App) optionsPath() string { return filepath.Join(a.Root, "options.json") }

func (a *App) writeFile(path string, data []byte) {
	a.t.Helper()
	// Renamed into place: a fake CLI may be reading it.
	tmp := path + ".new"
	if err := os.WriteFile(tmp, data, 0o644); err != nil {
		a.t.Fatal(err)
	}
	if err := os.Rename(tmp, path); err != nil {
		a.t.Fatal(err)
	}
}

func (a *App) writeOptions() {
	a.t.Helper()
	b, err := json.MarshalIndent(a.doc, "", "  ")
	if err != nil {
		a.t.Fatal(err)
	}
	if a.editDocument != nil {
		b = a.editDocument(b)
	}
	a.writeFile(a.optionsPath(), b)
}

func (a *App) writeScenario(s fakeagent.Scenario) {
	a.t.Helper()
	a.writeFile(a.scenarioPath(), []byte(s.Encode()))
}

// Scenario installs the fake agent's scenario; later processes read it.
func (a *App) Scenario(s fakeagent.Scenario) {
	a.t.Helper()
	a.writeScenario(s)
}
