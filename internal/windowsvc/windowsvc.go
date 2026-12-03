// Package windowsvc is the Wails-bound windows surface both apps embed: boot registration for a
// page's window plus its persisted module mode.
package windowsvc

import "github.com/kirathecat/kira-studio/internal/ipcerr"

// Store is the read/write surface Service needs from an app's *repos.WindowsRepo; each app keeps
// its own mode vocabulary in its storage/model package.
type Store interface {
	EnsureExists(key string) error
	GetMode(key string) (string, error)
	SetMode(key, mode string) error
}

// Service is the shared bound type, embedded by each app's bridge.WindowsService so binding names
// stay app-local.
type Service struct {
	Windows Store

	OpenNewWindow func()
}

type EnsureArgs struct {
	WindowKey string `json:"windowKey"`
}

// EnsureResult returns the window's persisted mode to boot, so the mode store hydrates without a
// second round trip.
type EnsureResult struct {
	Mode string `json:"mode"`
}

// Ensure creates this window's `windows` row if missing: a no-op on the native shell, the only
// creator on a `-tags server` build.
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

type SetModeArgs struct {
	WindowKey string `json:"windowKey"`
	Mode      string `json:"mode"`
}

// SetMode persists this window's mode from a debounced writer, never synchronously from a mode-tab
// click: a mode switch schedules no write.
func (s *Service) SetMode(args SetModeArgs) error {
	if args.WindowKey == "" {
		return ipcerr.Required("windowKey")
	}
	return ipcerr.InternalErr(s.Windows.SetMode(args.WindowKey, args.Mode))
}

// OpenNew is the title bar's "New window" button, the same action as the menu command.
func (s *Service) OpenNew() error {
	if s.OpenNewWindow == nil {
		return ipcerr.Contract("windows: this build cannot open a window")
	}
	s.OpenNewWindow()
	return nil
}
