package bridge

import (
	"github.com/kirathecat/kira-studio/internal/terminal"
)

// TerminalService embeds terminal.BoundService because genwire takes a service's wire module from
// its type's package; app wiring sets ComposeAgent to ade.Tracker.Compose.
type TerminalService struct {
	*terminal.BoundService
}
