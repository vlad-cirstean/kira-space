// Package windowsvc is the one Wails-bound windows surface both apps embed — renderer-
// boot registration for the window a page is, plus this window's own persisted module mode.
package windowsvc

import "github.com/kirathecat/kira-studio/internal/ipcerr"

// Store is the read/write surface Service needs from an app's *repos.WindowsRepo; each app keeps
// its own mode vocabulary in its storage/model package.
type Store interface {
	EnsureExists(key string) error
	GetMode(key string) (string, error)
	SetMode(key, mode string) error
}

// Service is the shared bound type: each app's bridge.WindowsService is `struct{ *windowsvc.Service
// }`, so Wails builds the call FQN from the registered type's package and binding names stay
// app-local while method bodies live here once.
type Service struct {
	Windows Store

	OpenNewWindow func()
}

// EnsureArgs is Ensure's own wire shape.
type EnsureArgs struct {
	WindowKey string `json:"windowKey"`
}

// EnsureResult carries this window's persisted mode back to the boot sequence, which calls Ensure
// first, so each app's state/mode.ts modeState.active hydrates without a second round trip.
type EnsureResult struct {
	Mode string `json:"mode"`
}

// Ensure registers this page's windowKey with a `windows` row if missing: a no-op on the native
// shell (main.go created it before the page loaded), the only creator on a `-tags server` build.
func (s *Service) Ensure(args EnsureArgs) (EnsureResult, error) {
	if args.WindowKey == "" {
		return EnsureResult{}, ipcerr.Required("windowKey")
	}
	if err := s.Windows.EnsureExists(args.WindowKey); err != nil {
		return EnsureResult{}, ipcerr.InternalErr(err)
	}
	mode, err := s.Windows.GetMode(args.WindowKey)
	if err != nil {
		return EnsureResult{}, ipcerr.InternalErr(err)
	}
	return EnsureResult{Mode: mode}, nil
}

// SetModeArgs is SetMode's own wire shape.
type SetModeArgs struct {
	WindowKey string `json:"windowKey"`
	Mode      string `json:"mode"`
}

// SetMode persists this window's mode, called from a debounced writer (state/mode.ts), never
// synchronously from a mode-tab click (Studio invariant in both apps: a mode switch schedules no
// write).
func (s *Service) SetMode(args SetModeArgs) error {
	if args.WindowKey == "" {
		return ipcerr.Required("windowKey")
	}
	return ipcerr.InternalErr(s.Windows.SetMode(args.WindowKey, args.Mode))
}

// OpenNew is the title bar's "New window" button — the same action as the ⇧⌘N menu command, reached
// from the renderer for the first time.
func (s *Service) OpenNew() error {
	if s.OpenNewWindow == nil {
		return ipcerr.Contract("windows: this build cannot open a window")
	}
	s.OpenNewWindow()
	return nil
}
