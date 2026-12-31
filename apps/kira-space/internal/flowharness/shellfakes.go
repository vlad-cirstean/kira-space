package flowharness

import (
	"context"
	"sync"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/editorlaunch"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/localauth"
	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/harness/claude"
	"github.com/kirathecat/kira-studio/internal/shell"
	"github.com/kirathecat/kira-studio/internal/sidecar/hostcall"
)

// EditorLauncher records paths opened in the code editor; SetMissing makes Open fail as without VS
// Code.
type EditorLauncher struct {
	mu      sync.Mutex
	opened  [][]string
	missing bool
}

func (e *EditorLauncher) Open(paths []string) error {
	e.mu.Lock()
	defer e.mu.Unlock()
	if e.missing {
		return editorlaunch.ErrNotFound
	}
	e.opened = append(e.opened, append([]string(nil), paths...))
	return nil
}

func (e *EditorLauncher) Opened() [][]string {
	e.mu.Lock()
	defer e.mu.Unlock()
	return append([][]string(nil), e.opened...)
}

func (e *EditorLauncher) SetMissing(missing bool) {
	e.mu.Lock()
	defer e.mu.Unlock()
	e.missing = missing
}

// Dialogs is rig.Dialogs behind the app's dialog seam.
type Dialogs struct{ rig.Dialogs }

func (d *Dialogs) SaveFile(req bridge.SaveFileRequest) (string, error) {
	return d.Dialogs.SaveFile(hostcall.SaveFileArgs(req)), nil
}

func (d *Dialogs) OpenFile(req bridge.OpenFileRequest) (string, error) {
	return d.Dialogs.OpenFile(hostcall.OpenFileArgs(req)), nil
}

func (d *Dialogs) OpenDirectory(req bridge.OpenDirectoryRequest) (string, error) {
	return d.Dialogs.OpenDirectory(hostcall.OpenDirectoryArgs(req)), nil
}

func (d *Dialogs) OpenFiles(req bridge.OpenFilesRequest) ([]string, error) {
	return d.Dialogs.OpenFiles(hostcall.OpenFileArgs(req)), nil
}

type WindowManager struct {
	mu           sync.Mutex
	Opened       []shell.WindowRecord
	Closed       []string
	Focused      []string
	Titles       map[string]string
	NewWindows   int
	OpenedPopups []string
	OpenedKeyed  []string
	Known        map[string]bool
	appFocused   bool
	Geom         []shell.WindowGeom
	OpenedTorn   []shell.WindowRecord
}

func (w *WindowManager) SetGeometry(geoms ...shell.WindowGeom) {
	w.mu.Lock()
	defer w.mu.Unlock()
	w.Geom = append([]shell.WindowGeom(nil), geoms...)
	for _, g := range geoms {
		w.Known[g.Key] = true
	}
}

func (w *WindowManager) geometry() []shell.WindowGeom {
	w.mu.Lock()
	defer w.mu.Unlock()
	return append([]shell.WindowGeom(nil), w.Geom...)
}

func (w *WindowManager) openTorn(rec shell.WindowRecord) {
	w.mu.Lock()
	defer w.mu.Unlock()
	w.OpenedTorn = append(w.OpenedTorn, rec)
	w.Known[rec.Key] = true
	g := shell.WindowGeom{Key: rec.Key, Order: rec.Order}
	if rec.Bounds != nil {
		g.Bounds = *rec.Bounds
	}
	w.Geom = append(w.Geom, g)
}

// SetAppFocused sets what AppFocused reports; default false.
func (w *WindowManager) SetAppFocused(v bool) {
	w.mu.Lock()
	defer w.mu.Unlock()
	w.appFocused = v
}

func (w *WindowManager) AppFocused() bool {
	w.mu.Lock()
	defer w.mu.Unlock()
	return w.appFocused
}

func newWindowManager() *WindowManager {
	return &WindowManager{Titles: map[string]string{}, Known: map[string]bool{}}
}

func (w *WindowManager) OpenWindow(rec shell.WindowRecord) {
	w.mu.Lock()
	defer w.mu.Unlock()
	w.Opened = append(w.Opened, rec)
	w.Known[rec.Key] = true
}

func (w *WindowManager) CloseWindow(key string) bool {
	w.mu.Lock()
	defer w.mu.Unlock()
	w.Closed = append(w.Closed, key)
	known := w.Known[key]
	delete(w.Known, key)
	return known
}

func (w *WindowManager) live(key string) bool {
	w.mu.Lock()
	defer w.mu.Unlock()
	return w.Known[key]
}

func (w *WindowManager) forget(key string) {
	w.mu.Lock()
	defer w.mu.Unlock()
	delete(w.Known, key)
}

func (w *WindowManager) FocusWindow(key string) bool {
	w.mu.Lock()
	defer w.mu.Unlock()
	w.Focused = append(w.Focused, key)
	return w.Known[key]
}

func (w *WindowManager) SetWindowTitle(key, title string) {
	w.mu.Lock()
	defer w.mu.Unlock()
	w.Titles[key] = title
}

func (w *WindowManager) openKeyed(key string) {
	w.mu.Lock()
	defer w.mu.Unlock()
	w.OpenedKeyed = append(w.OpenedKeyed, key)
	w.Known[key] = true
}

func (w *WindowManager) openPopup(key string) {
	w.mu.Lock()
	defer w.mu.Unlock()
	w.OpenedPopups = append(w.OpenedPopups, key)
	w.Known[key] = true
}

// openNew counts OpenNewWindow invocations into NewWindows.
func (w *WindowManager) openNew() {
	w.mu.Lock()
	defer w.mu.Unlock()
	w.NewWindows++
}

// McpInstaller records installs, never touching the real claude config.
type McpInstaller struct {
	mu       sync.Mutex
	Installs []McpInstall
	Known    map[string]bool
}

// McpInstall is one Install call.
type McpInstall struct{ Name, URL, Token string }

func (m *McpInstaller) Status() harness.InstallStatus { return harness.InstallStatus{} }

func (m *McpInstaller) Install(_ context.Context, name, url, token string) harness.InstallResult {
	m.mu.Lock()
	defer m.mu.Unlock()
	m.Installs = append(m.Installs, McpInstall{name, url, token})
	return harness.InstallResult{Outcome: harness.OutcomeInstalled}
}

func (m *McpInstaller) InstallCalls() []McpInstall {
	m.mu.Lock()
	defer m.mu.Unlock()
	return append([]McpInstall(nil), m.Installs...)
}

func (m *McpInstaller) Registered(_ context.Context, name string) (bool, error) {
	m.mu.Lock()
	defer m.mu.Unlock()
	return m.Known[name], nil
}

func (m *McpInstaller) Command(name, url, helperPath string) string {
	return claude.New().MCPInstaller().Command(name, url, helperPath)
}

// OSAuth scripts the OS authentication prompt; unavailable by default, so a reveal needs in-app
// confirmation.
type OSAuth struct {
	mu        sync.Mutex
	available bool
	outcome   localauth.Outcome
	Prompts   []string
}

func (o *OSAuth) Script(available bool, outcome localauth.Outcome) {
	o.mu.Lock()
	defer o.mu.Unlock()
	o.available, o.outcome = available, outcome
}

func (o *OSAuth) evaluate(reason string) (localauth.Outcome, error) {
	o.mu.Lock()
	defer o.mu.Unlock()
	o.Prompts = append(o.Prompts, reason)
	return o.outcome, nil
}

func (o *OSAuth) isAvailable() bool {
	o.mu.Lock()
	defer o.mu.Unlock()
	return o.available
}

// ProofShell stands in for the window manager under the proof window: it records opens and raises.
type ProofShell struct {
	mu     sync.Mutex
	live   map[string]bool
	Opened []shell.WindowRecord
	Raised []string
	Titles map[string]string
}

func (p *ProofShell) Keys() []string {
	p.mu.Lock()
	defer p.mu.Unlock()
	keys := make([]string, 0, len(p.live))
	for k := range p.live {
		keys = append(keys, k)
	}
	return keys
}

func (p *ProofShell) Focus(key string) bool {
	p.mu.Lock()
	defer p.mu.Unlock()
	p.Raised = append(p.Raised, key)
	return p.live[key]
}

func (p *ProofShell) SetTitle(key, title string) bool {
	p.mu.Lock()
	defer p.mu.Unlock()
	if p.Titles == nil {
		p.Titles = map[string]string{}
	}
	p.Titles[key] = title
	return p.live[key]
}

func (p *ProofShell) Open(rec shell.WindowRecord) {
	p.mu.Lock()
	defer p.mu.Unlock()
	if p.live == nil {
		p.live = map[string]bool{}
	}
	p.live[rec.Key] = true
	p.Opened = append(p.Opened, rec)
}

func (p *ProofShell) Close(key string) {
	p.mu.Lock()
	defer p.mu.Unlock()
	delete(p.live, key)
}
