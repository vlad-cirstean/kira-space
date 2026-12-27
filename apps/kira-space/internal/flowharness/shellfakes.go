package flowharness

import (
	"context"
	"os"
	"path/filepath"
	"sync"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/editorlaunch"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/localauth"
	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/harness/claude"
	"github.com/kirathecat/kira-studio/internal/shell"
)

// Browser records OpenURL calls.
type Browser struct {
	mu   sync.Mutex
	URLs []string
	Err  error
}

func (b *Browser) OpenURL(url string) error {
	b.mu.Lock()
	defer b.mu.Unlock()
	b.URLs = append(b.URLs, url)
	return b.Err
}

func (b *Browser) Opened() []string {
	b.mu.Lock()
	defer b.mu.Unlock()
	return append([]string(nil), b.URLs...)
}

type FileOpener struct {
	mu       sync.Mutex
	opened   []string
	revealed []string
}

func (f *FileOpener) OpenFile(path string) error {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.opened = append(f.opened, path)
	return nil
}

func (f *FileOpener) RevealFile(path string) error {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.revealed = append(f.revealed, path)
	return nil
}

func (f *FileOpener) OpenedFiles() []string {
	f.mu.Lock()
	defer f.mu.Unlock()
	return append([]string(nil), f.opened...)
}

func (f *FileOpener) RevealedFiles() []string {
	f.mu.Lock()
	defer f.mu.Unlock()
	return append([]string(nil), f.revealed...)
}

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

type ClipImage struct {
	Name string
	Data []byte
}

// ImageClipboard records multi-image writes; multi is off by default.
type ImageClipboard struct {
	mu     sync.Mutex
	multi  bool
	fail   error
	writes [][]ClipImage
}

// SetMulti turns multi-image support on or off.
func (c *ImageClipboard) SetMulti(v bool) {
	c.mu.Lock()
	defer c.mu.Unlock()
	c.multi = v
}

func (c *ImageClipboard) SetFail(err error) {
	c.mu.Lock()
	defer c.mu.Unlock()
	c.fail = err
}

func (c *ImageClipboard) MultiImage() bool {
	c.mu.Lock()
	defer c.mu.Unlock()
	return c.multi
}

// WriteImages reads each file now, as the real clipboard does.
func (c *ImageClipboard) WriteImages(paths []string) error {
	batch := make([]ClipImage, 0, len(paths))
	for _, p := range paths {
		data, err := os.ReadFile(p)
		if err != nil {
			return err
		}
		batch = append(batch, ClipImage{Name: filepath.Base(p), Data: data})
	}
	c.mu.Lock()
	defer c.mu.Unlock()
	if c.fail != nil {
		return c.fail
	}
	c.writes = append(c.writes, batch)
	return nil
}

func (c *ImageClipboard) Writes() [][]ClipImage {
	c.mu.Lock()
	defer c.mu.Unlock()
	return append([][]ClipImage(nil), c.writes...)
}

// Dialogs answers the native pickers from queues; an empty queue answers like a cancel.
type Dialogs struct {
	mu          sync.Mutex
	directories []string
	files       [][]string
	single      []string
	// Requests records every call, in order.
	Directory []bridge.OpenDirectoryRequest
	Files     []bridge.OpenFilesRequest
	File      []bridge.OpenFileRequest
	Save      []bridge.SaveFileRequest
	saves     []string
}

func (d *Dialogs) AnswerSave(path string) {
	d.mu.Lock()
	defer d.mu.Unlock()
	d.saves = append(d.saves, path)
}

func (d *Dialogs) SaveFile(req bridge.SaveFileRequest) (string, error) {
	d.mu.Lock()
	defer d.mu.Unlock()
	d.Save = append(d.Save, req)
	if len(d.saves) == 0 {
		return "", nil
	}
	p := d.saves[0]
	d.saves = d.saves[1:]
	return p, nil
}

func (d *Dialogs) AnswerFile(path string) {
	d.mu.Lock()
	defer d.mu.Unlock()
	d.single = append(d.single, path)
}

func (d *Dialogs) OpenFile(req bridge.OpenFileRequest) (string, error) {
	d.mu.Lock()
	defer d.mu.Unlock()
	d.File = append(d.File, req)
	if len(d.single) == 0 {
		return "", nil
	}
	p := d.single[0]
	d.single = d.single[1:]
	return p, nil
}

func (d *Dialogs) AnswerDirectory(path string) {
	d.mu.Lock()
	defer d.mu.Unlock()
	d.directories = append(d.directories, path)
}

func (d *Dialogs) AnswerFiles(paths ...string) {
	d.mu.Lock()
	defer d.mu.Unlock()
	d.files = append(d.files, paths)
}

func (d *Dialogs) OpenDirectory(req bridge.OpenDirectoryRequest) (string, error) {
	d.mu.Lock()
	defer d.mu.Unlock()
	d.Directory = append(d.Directory, req)
	if len(d.directories) == 0 {
		return "", nil
	}
	p := d.directories[0]
	d.directories = d.directories[1:]
	return p, nil
}

func (d *Dialogs) OpenFiles(req bridge.OpenFilesRequest) ([]string, error) {
	d.mu.Lock()
	defer d.mu.Unlock()
	d.Files = append(d.Files, req)
	if len(d.files) == 0 {
		return nil, nil
	}
	p := d.files[0]
	d.files = d.files[1:]
	return p, nil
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

type KeepAwakeDriver struct {
	mu       sync.Mutex
	held     bool
	Acquires int
	Releases int
	// OnRelease runs inside Release. A test blocks it to hold a quit part-way through teardown.
	OnRelease func()
}

func (k *KeepAwakeDriver) Acquire() error {
	k.mu.Lock()
	defer k.mu.Unlock()
	k.held = true
	k.Acquires++
	return nil
}

func (k *KeepAwakeDriver) Release() {
	k.mu.Lock()
	k.held = false
	k.Releases++
	hook := k.OnRelease
	k.mu.Unlock()
	if hook != nil {
		hook()
	}
}

func (k *KeepAwakeDriver) Supported() bool { return true }

func (k *KeepAwakeDriver) Held() bool {
	k.mu.Lock()
	defer k.mu.Unlock()
	return k.held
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

// WindowFocus records window raises in order and keeps the focus state a raise sets.
type WindowFocus struct {
	mu      sync.Mutex
	keys    []string
	focused map[string]bool
}

func (w *WindowFocus) Focused(key string) bool {
	w.mu.Lock()
	defer w.mu.Unlock()
	return w.focused[key]
}

func (w *WindowFocus) Focus(key string) bool {
	w.mu.Lock()
	defer w.mu.Unlock()
	if w.focused == nil {
		w.focused = map[string]bool{}
	}
	w.keys = append(w.keys, key)
	w.focused[key] = true
	return true
}

func (w *WindowFocus) Blur() {
	w.mu.Lock()
	defer w.mu.Unlock()
	w.focused = nil
}

func (w *WindowFocus) Keys() []string {
	w.mu.Lock()
	defer w.mu.Unlock()
	return append([]string(nil), w.keys...)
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
