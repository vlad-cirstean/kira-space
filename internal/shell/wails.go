package shell

import (
	"errors"
	"sync/atomic"

	"github.com/kirathecat/kira-studio/internal/appevent"
	"github.com/wailsapp/wails/v3/pkg/application"
	"github.com/wailsapp/wails/v3/pkg/events"
)

// wails.go is the Wails adapters. Nothing else in this package's own callers below the app's own
// composition root imports pkg/application.

// emitter satisfies appevent.Emitter. EventManager.Emit takes data ...any: one argument expresses a
// payload-free signal or a real payload alike. app is nil until attach runs (NewDeferredEmitter).
type emitter struct {
	app atomic.Pointer[application.App] // written by attach on main, read from any goroutine
}

func (e *emitter) Emit(name string, data any) {
	app := e.app.Load()
	if app == nil {
		return
	}
	app.Event.Emit(name, data)
}

// EmitFocused delivers to the focused window ([NSApp mainWindow] on macOS); with no focused window
// it is a silent no-op, like EmitTo's no-live-target case, never a broadcast fallback.
func (e *emitter) EmitFocused(name string, data any) {
	app := e.app.Load()
	if app == nil {
		return
	}
	win := app.Window.Current()
	if win == nil {
		return
	}
	win.DispatchWailsEvent(&application.CustomEvent{Name: name, Data: data})
}

// NewDeferredEmitter builds an appevent.Emitter usable before application.New returns the *App:
// appcore.Deps.Events and the Quitter's Signaller (whose ShouldQuit method value needs an allocated
// Quitter) are needed before New can run. Call attach with the real *App right after New returns,
// before anything emits.
func NewDeferredEmitter() (e appevent.Emitter, attach func(*application.App)) {
	em := &emitter{}
	return em, func(app *application.App) { em.app.Store(app) }
}

// Dialogs is the Wails adapter behind each app's bound-service Dialogs interface; it takes plain
// parameters because the bridge request structs are Wails-bound types, and moving them would move
// the generated @bindings model. Each app's internal/appshell destructures its request struct into
// these calls. Panels attach to the main window as sheets, not free-floating modals.
type Dialogs struct {
	target atomic.Pointer[dialogTarget] // set once by attach, read from bound-method goroutines
}

type dialogTarget struct {
	app    *application.App
	window func() application.Window
}

func (d *Dialogs) attached() (*dialogTarget, error) {
	t := d.target.Load()
	if t == nil {
		return nil, errors.New("no application")
	}
	return t, nil
}

func (d *Dialogs) SaveFile(directory, filename string) (string, error) {
	t, err := d.attached()
	if err != nil {
		return "", err
	}
	dlg := t.app.Dialog.SaveFile().AttachToWindow(t.window())
	if directory != "" {
		dlg.SetDirectory(directory)
	}
	if filename != "" {
		dlg.SetFilename(filename)
	}
	return dlg.PromptForSingleSelection()
}

func (d *Dialogs) OpenFile(title, filterName, filterPattern string) (string, error) {
	t, err := d.attached()
	if err != nil {
		return "", err
	}
	dlg := t.app.Dialog.OpenFile().AttachToWindow(t.window())
	if title != "" {
		dlg.SetTitle(title)
	}
	if filterName != "" {
		dlg.AddFilter(filterName, filterPattern)
	}
	return dlg.PromptForSingleSelection()
}

// OpenMultipleFiles is OpenFile with several selections allowed. An empty result is a cancel.
func (d *Dialogs) OpenMultipleFiles(title, filterName, filterPattern string) ([]string, error) {
	t, err := d.attached()
	if err != nil {
		return nil, err
	}
	dlg := t.app.Dialog.OpenFile().AttachToWindow(t.window()).CanChooseFiles(true)
	if title != "" {
		dlg.SetTitle(title)
	}
	if filterName != "" {
		dlg.AddFilter(filterName, filterPattern)
	}
	return dlg.PromptForMultipleSelection()
}

// OpenDirectory is OpenFile's panel in directory-picking mode (CanChooseDirectories and
// CanChooseFiles on Wails v3's OpenFileDialogStruct).
func (d *Dialogs) OpenDirectory(title string) (string, error) {
	t, err := d.attached()
	if err != nil {
		return "", err
	}
	dlg := t.app.Dialog.OpenFile().AttachToWindow(t.window()).CanChooseFiles(false).CanChooseDirectories(true)
	if title != "" {
		dlg.SetTitle(title)
	}
	return dlg.PromptForSingleSelection()
}

// NewDeferredDialogs is NewDeferredEmitter's counterpart for FilesService: built into the Services
// list before the *App and main-window func a dialog needs exist. Call attach with both right after
// New returns.
func NewDeferredDialogs() (d *Dialogs, attach func(app *application.App, window func() application.Window)) {
	da := &Dialogs{}
	return da, func(app *application.App, window func() application.Window) {
		da.target.Store(&dialogTarget{app: app, window: window})
	}
}

// browserOpener satisfies each app's own bridge.Browser (OpenURL(url string) error) over the real
// Wails BrowserManager. app is nil until attach runs — see NewDeferredBrowser.
type browserOpener struct {
	app atomic.Pointer[application.App]
}

func (b *browserOpener) OpenURL(url string) error {
	app := b.app.Load()
	if app == nil {
		return errors.New("no application")
	}
	return app.Browser.OpenURL(url)
}

// NewDeferredBrowser is the same for UpdateService and GitHubService: built before the *App a
// browser open needs exists; call attach with the real *App right after New returns.
func NewDeferredBrowser() (b *browserOpener, attach func(*application.App)) {
	bo := &browserOpener{}
	return bo, func(app *application.App) { bo.app.Store(app) }
}

// fileOpener opens a local file in the default app or reveals it in the file manager over the real
// Wails managers. app is nil until attach runs — see NewDeferredFileOpener.
type fileOpener struct {
	app atomic.Pointer[application.App]
}

func (f *fileOpener) OpenFile(path string) error {
	app := f.app.Load()
	if app == nil {
		return errors.New("no application")
	}
	return app.Browser.OpenFile(path)
}

func (f *fileOpener) RevealFile(path string) error {
	app := f.app.Load()
	if app == nil {
		return errors.New("no application")
	}
	return app.Env.OpenFileManager(path, true)
}

// NewDeferredFileOpener is NewDeferredBrowser's counterpart for the proof folder reveal. attach
// must be called with the real *App immediately after New returns.
func NewDeferredFileOpener() (f *fileOpener, attach func(*application.App)) {
	fo := &fileOpener{}
	return fo, func(app *application.App) { fo.app.Store(app) }
}

// AttachReopen is src/main/index.ts:141-145's `activate` handler: on macOS, closing the last window
// leaves the app running, and clicking the Dock icon brings a window back.
func AttachReopen(app *application.App, newWindow func()) (detach func()) {
	return app.Event.OnApplicationEvent(events.Mac.ApplicationShouldHandleReopen, func(*application.ApplicationEvent) {
		if len(app.Window.GetAll()) == 0 {
			newWindow()
		}
	})
}
