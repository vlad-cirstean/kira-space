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
