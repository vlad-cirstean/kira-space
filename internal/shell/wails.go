package shell

import (
	"errors"
	"sync/atomic"

	"github.com/kirathecat/kira-studio/internal/appevent"
	"github.com/wailsapp/wails/v3/pkg/application"
	"github.com/wailsapp/wails/v3/pkg/events"
)

// wails.go holds the Wails adapters; only the app's composition root imports pkg/application below
// it.

// emitter satisfies appevent.Emitter; Emit takes `data ...any`, so one argument is a payload-free
// signal or a payload. app is nil until attach runs.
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

// EmitFocused delivers to the focused window; with none it is a silent no-op like EmitTo with no
// live target, never a broadcast.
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

// NewDeferredEmitter builds an appevent.Emitter usable before application.New returns the *App,
// since Deps.Events and the Quitter's Signaller are needed earlier; call attach right after New.
func NewDeferredEmitter() (e appevent.Emitter, attach func(*application.App)) {
	em := &emitter{}
	return em, func(app *application.App) { em.app.Store(app) }
}

// Dialogs is the Wails adapter behind each app's bound Dialogs interface, taking plain parameters
// so the request structs stay out of the @bindings model.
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

// OpenMultipleFiles is OpenFile with several selections allowed; an empty result is a cancel.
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

// NewDeferredDialogs is NewDeferredEmitter's counterpart for FilesService; call attach with the
// *App and main-window func right after New.
func NewDeferredDialogs() (d *Dialogs, attach func(app *application.App, window func() application.Window)) {
	da := &Dialogs{}
	return da, func(app *application.App, window func() application.Window) {
		da.target.Store(&dialogTarget{app: app, window: window})
	}
}

// browserOpener satisfies each app's bridge.Browser over the real Wails BrowserManager; app is nil
// until attach runs.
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

// NewDeferredBrowser is the same for UpdateService and GitHubService; call attach right after New.
func NewDeferredBrowser() (b *browserOpener, attach func(*application.App)) {
	bo := &browserOpener{}
	return bo, func(app *application.App) { bo.app.Store(app) }
}

// fileOpener opens a file in the default app or reveals it in the file manager; app is nil until
// attach runs.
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

// NewDeferredFileOpener is NewDeferredBrowser's counterpart for the proof folder reveal; call
// attach right after New.
func NewDeferredFileOpener() (f *fileOpener, attach func(*application.App)) {
	fo := &fileOpener{}
	return fo, func(app *application.App) { fo.app.Store(app) }
}

// WailsWindow is the Window over a Wails window.
type WailsWindow struct{ W *application.WebviewWindow }

func (w WailsWindow) Close() { w.W.Close() }

func (w WailsWindow) Raise() {
	// The App-level unhide does not self-dispatch; AppKit aborts when [NSApp unhide:] runs off the
	// main thread.
	application.InvokeSync(unhideApp)
	w.W.Show()
	w.W.UnMinimise()
	w.W.Focus()
}

func (w WailsWindow) SetTitle(title string) { w.W.SetTitle(title) }

func (w WailsWindow) Bounds() WindowBounds { return boundsFromRect(w.W.Bounds()) }

func (w WailsWindow) Focused() bool { return w.W.IsFocused() }

func (w WailsWindow) Hidden() bool { return !w.W.IsVisible() || w.W.IsMinimised() }

// AnyWails is registry.Any as the Wails window a dialog attaches to; nil with none.
func AnyWails(r *WindowRegistry) application.Window {
	if w, ok := r.Any().(WailsWindow); ok {
		return w.W
	}
	return nil
}

// AttachReopen is src/main/index.ts:141-145's `activate` handler: on macOS closing the last window
// leaves the app running and a Dock click brings one back.
func AttachReopen(app *application.App, newWindow func()) (detach func()) {
	return app.Event.OnApplicationEvent(events.Mac.ApplicationShouldHandleReopen, func(*application.ApplicationEvent) {
		if len(app.Window.GetAll()) == 0 {
			newWindow()
		}
	})
}
