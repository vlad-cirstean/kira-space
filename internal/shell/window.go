package shell

import (
	"log/slog"
	"time"

	"github.com/wailsapp/wails/v3/pkg/application"
	"github.com/wailsapp/wails/v3/pkg/events"
)

const boundsDebounce = 300 * time.Millisecond

const (
	defaultWindowWidth  = 1280
	defaultWindowHeight = 800

	minWindowWidth  = 1024
	minWindowHeight = 640

	windowSizeMargin = 40
)

// Windows is a WindowStore: each app's own *repos.WindowsRepo behind a one-line adapter.
type WindowDeps struct {
	Windows   WindowStore
	StartedAt time.Time
}

// Options builds a window's options from its record: stored rectangle or clamped default, at
// `/?window=<key>`, read before hydrateTabs() runs.
func Options(sec SecurityOptions, w WindowRecord, primaryWorkArea *application.Rect, cfg Config) application.WebviewWindowOptions {
	width, height := DefaultBounds(primaryWorkArea)
	opts := application.WebviewWindowOptions{
		// `Title` stays: AppKit uses it for the window list and Mission Control even with
		// `HideTitle: true`.
		Title:     cfg.WindowTitle,
		Width:     width,
		Height:    height,
		MinWidth:  minWindowWidth,
		MinHeight: minWindowHeight,
		// Matches --kira-bg-chrome (#161618, tokens.css); the old #18181B showed once the title-bar
		// strip became the app's own paint.
		BackgroundColour: application.NewRGB(22, 22, 24),
		URL:              "/?window=" + w.Key,
		Name:             w.Key,
		Permissions:      sec.Permissions,
		EnableFileDrop:   false,
		// Not `Frameless`: it hides the traffic lights. No toolbar: the compact unified one draws
		// them smaller than native.
		Mac: application.MacWindow{
			WebviewPreferences: sec.Webview,
			TitleBar: application.MacTitleBar{
				AppearsTransparent: true,
				HideTitle:          true,
				FullSizeContent:    true,
			},
		},
	}

	if w.Bounds != nil {
		b := w.Bounds
		opts.Width = int(b.Width)
		opts.Height = int(b.Height)
		opts.X = int(b.X)
		opts.Y = int(b.Y)
		opts.InitialPosition = application.WindowXY
	}
	return opts
}

// DefaultBounds is the first-launch size: 1280×800, shrunk only to fit a smaller primary screen; a
// same-size panel would overlap the menu bar and Dock.
func DefaultBounds(work *application.Rect) (width, height int) {
	return FitSize(work, defaultWindowWidth, defaultWindowHeight)
}

// FitSize shrinks a size to the work area minus windowSizeMargin, never under the app floor or
// grown; a nil or empty area leaves it.
func FitSize(work *application.Rect, width, height int) (int, int) {
	if work == nil || work.Width <= 0 || work.Height <= 0 {
		return width, height
	}
	w := min(max(min(width, work.Width-windowSizeMargin), minWindowWidth), width)
	h := min(max(min(height, work.Height-windowSizeMargin), minWindowHeight), height)
	return w, h
}

func boundsFromRect(r application.Rect) WindowBounds {
	return WindowBounds{
		X:      float64(r.X),
		Y:      float64(r.Y),
		Width:  float64(r.Width),
		Height: float64(r.Height),
	}
}

// Attach wires debounced (300ms, window.ts's BOUNDS_DEBOUNCE_MS) resize and move persistence for
// this window's `windows` row.
func Attach(win *application.WebviewWindow, d WindowDeps, key string) (detach func()) {
	changed, cancel := PersistBounds(d.Windows, key, func() WindowBounds { return boundsFromRect(win.Bounds()) })

	offResize := win.OnWindowEvent(events.Common.WindowDidResize, func(*application.WindowEvent) {
		changed()
	})
	offMove := win.OnWindowEvent(events.Common.WindowDidMove, func(*application.WindowEvent) {
		changed()
	})
	// window.ts's closed handler only clears its pending timeout, never flushes; parity: a write in
	// flight at close is dropped.
	offClosing := win.OnWindowEvent(events.Common.WindowClosing, func(*application.WindowEvent) {
		cancel()
	})
	offReady := win.OnWindowEvent(events.Common.WindowRuntimeReady, func(*application.WindowEvent) {
		ms := time.Since(d.StartedAt).Milliseconds()
		slog.Info("did-finish-load", "scope", "startup", "uptimeMs", ms)
	})

	// trace. WindowDidChangeSpace may never fire (AppKit has no such window notification).
	traced := []struct {
		t    events.WindowEventType
		name string
	}{
		{events.Mac.WindowDidBecomeKey, "WindowDidBecomeKey"},
		{events.Mac.WindowDidResignKey, "WindowDidResignKey"},
		{events.Mac.WindowDidChangeOcclusionState, "WindowDidChangeOcclusionState"},
		{events.Mac.WindowDidChangeScreen, "WindowDidChangeScreen"},
		{events.Mac.WindowDidChangeSpace, "WindowDidChangeSpace"},
	}
	traceOffs := make([]func(), 0, len(traced))
	for _, e := range traced {
		traceOffs = append(traceOffs, win.OnWindowEvent(e.t, func(*application.WindowEvent) {
			slog.Debug("window event", "scope", "window", "key", key, "event", e.name)
		}))
	}

	return func() {
		offResize()
		offMove()
		offClosing()
		offReady()
		for _, off := range traceOffs {
			off()
		}
		cancel()
	}
}

// PersistBounds writes key's bounds to store, debounced, each time changed is called; read runs at
// write time. cancel drops a pending write.
func PersistBounds(store WindowStore, key string, read func() WindowBounds) (changed, cancel func()) {
	db := newDebouncer(boundsDebounce)
	persist := func() {
		if err := store.SetBounds(key, read()); err != nil {
			slog.Warn("persist window bounds failed", "scope", "window", "key", key, "err", err)
		}
	}
	return func() { db.trigger(persist) }, db.cancel
}

const cascadeStep = 24

// Returns nil when there is no window to cascade from (the first window, or Linux where Current()
// never resolves one).
func CascadeFrom(from application.Window) *WindowBounds {
	if from == nil {
		return nil
	}
	return cascadeRect(from.Bounds(), workAreaOf(from))
}

// CascadeFromSized is CascadeFrom at a wanted size fitted to the work area; nil with no window to
// cascade from.
func CascadeFromSized(from application.Window, width, height int) *WindowBounds {
	if from == nil {
		return nil
	}
	return cascadeSized(from.Bounds(), workAreaOf(from), width, height)
}

// cascadeSized judges the wrap at the new size, so a larger window still lands on screen.
func cascadeSized(from application.Rect, work *application.Rect, width, height int) *WindowBounds {
	from.Width, from.Height = FitSize(work, width, height)
	return cascadeRect(from, work)
}

func workAreaOf(from application.Window) *application.Rect {
	if screen, err := from.GetScreen(); err == nil && screen != nil {
		return &screen.WorkArea
	}
	return nil
}

// cascadeRect is CascadeFrom's pure arithmetic, split out to test the offset and wrap rule without
// a live window.
func cascadeRect(from application.Rect, work *application.Rect) *WindowBounds {
	x, y := from.X+cascadeStep, from.Y+cascadeStep
	if work != nil {
		if x+from.Width > work.X+work.Width || y+from.Height > work.Y+work.Height {
			x, y = work.X, work.Y
		}
		if x < work.X {
			x = work.X
		}
		if y < work.Y {
			y = work.Y
		}
	}
	return &WindowBounds{X: float64(x), Y: float64(y), Width: float64(from.Width), Height: float64(from.Height)}
}

func onAnyScreen(b application.Rect, work []application.Rect) bool {
	for _, w := range work {
		if b.X < w.X+w.Width && b.X+b.Width > w.X && b.Y < w.Y+w.Height && b.Y+b.Height > w.Y {
			return true
		}
	}
	return false
}

// EnsureOnScreen moves a window restored with bounds overlapping no current screen (an unplugged
// display) to the primary work-area origin.
func EnsureOnScreen(win *application.WebviewWindow, app *application.App) {
	screens := app.Screen.GetAll()
	work := make([]application.Rect, 0, len(screens))
	for _, sc := range screens {
		work = append(work, sc.WorkArea)
	}
	primary := app.Screen.GetPrimary()
	if len(work) == 0 || primary == nil || onAnyScreen(win.Bounds(), work) {
		return
	}
	win.SetPosition(primary.WorkArea.X, primary.WorkArea.Y)
}
