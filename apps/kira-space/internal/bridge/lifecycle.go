package bridge

import (
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/shell"
)

// Flusher is the quit-handshake ack seam; *shell.Quitter satisfies it.
type Flusher interface{ Flushed(windowKey string) }

// WindowFlusher is the per-window close-flush ack seam; *shell.CloseFlushCoordinator satisfies it.
type WindowFlusher interface{ Ack(windowKey string) }

// LifecycleService carries the renderer's flush acks; a nil flusher is a no-op.
type LifecycleService struct {
	Flusher       Flusher
	WindowFlusher WindowFlusher
	// Quit answers the quit confirmation popup; Live counts the work a quit would stop.
	Quit QuitControl
	Live func() shell.QuitStatus
	// Work records whether the quit stops the work that is live or leaves it running.
	Work QuitWork
	// Unsaved holds each window's count of files with unsaved edits and its close release.
	Unsaved UnsavedHolder
	// CloseWindow closes key's window; false when none is live.
	CloseWindow func(key string) bool
}

// UnsavedHolder is the close-hold seam. *shell.CloseFlushCoordinator satisfies it.
type UnsavedHolder interface {
	SetUnsaved(windowKey string, n int)
	Release(windowKey string)
}

// maxUnsavedFiles bounds a page's reported draft count.
const maxUnsavedFiles = 100_000

type LifecycleSetUnsavedArgs struct {
	WindowKey string `json:"windowKey"`
	Count     int    `json:"count"`
}

// SetUnsaved records how many files WindowKey's page holds with unsaved edits; above 0, closing
// that window asks first.
func (s *LifecycleService) SetUnsaved(args LifecycleSetUnsavedArgs) error {
	if args.WindowKey == "" {
		return ipcerr.Required("windowKey")
	}
	if args.Count < 0 || args.Count > maxUnsavedFiles {
		return ipcerr.Contract("count must be 0 to %d", maxUnsavedFiles)
	}
	if s.Unsaved != nil {
		s.Unsaved.SetUnsaved(args.WindowKey, args.Count)
	}
	return nil
}

type LifecycleWindowArgs struct {
	WindowKey string `json:"windowKey"`
}

// CloseDiscarding is the page's Discard answer to a held close: release the hold, then close.
func (s *LifecycleService) CloseDiscarding(args LifecycleWindowArgs) error {
	if args.WindowKey == "" {
		return ipcerr.Required("windowKey")
	}
	if s.Unsaved != nil {
		s.Unsaved.Release(args.WindowKey)
	}
	if s.CloseWindow != nil {
		s.CloseWindow(args.WindowKey)
	}
	return nil
}

// QuitWork is the seam for the popup's choice. *livework.Service satisfies it.
type QuitWork interface{ SetQuitStops(stop bool) }

// The popup's answers to ConfirmQuit.
const (
	QuitWorkStop = "stop"
	QuitWorkKeep = "keep"
)

// QuitControl is the quit-confirmation seam. *shell.Quitter satisfies it.
type QuitControl interface {
	ConfirmQuit()
	CancelQuit()
	Asking() bool
}

type LifecycleFlushedArgs struct {
	WindowKey string `json:"windowKey"`
}

func (s *LifecycleService) Flushed(args LifecycleFlushedArgs) {
	if s.Flusher != nil {
		s.Flusher.Flushed(args.WindowKey)
	}
}

type LifecycleWindowFlushedArgs struct {
	WindowKey string `json:"windowKey"`
}

func (s *LifecycleService) WindowFlushed(args LifecycleWindowFlushedArgs) {
	if s.WindowFlusher != nil {
		s.WindowFlusher.Ack(args.WindowKey)
	}
}

type LifecycleConfirmQuitArgs struct {
	Work string `json:"work"` // QuitWorkStop or QuitWorkKeep
}

// ConfirmQuit is the popup's "Stop all" or "Keep running". Any other value is refused and leaves
// the popup up.
func (s *LifecycleService) ConfirmQuit(args LifecycleConfirmQuitArgs) error {
	if args.Work != QuitWorkStop && args.Work != QuitWorkKeep {
		return ipcerr.Contract("work must be %q or %q", QuitWorkStop, QuitWorkKeep)
	}
	if s.Work != nil {
		s.Work.SetQuitStops(args.Work == QuitWorkStop)
	}
	if s.Quit != nil {
		s.Quit.ConfirmQuit()
	}
	return nil
}

// CancelQuit is the popup's Cancel.
func (s *LifecycleService) CancelQuit() {
	if s.Quit != nil {
		s.Quit.CancelQuit()
	}
}

// QuitStatus is the live work the confirmation popup lists.
func (s *LifecycleService) QuitStatus() (shell.QuitStatus, error) {
	var st shell.QuitStatus
	if s.Live != nil {
		st = s.Live()
	}
	st.Asking = s.Quit != nil && s.Quit.Asking()
	return st, nil
}
