package bridge

import (
	"github.com/kirathecat/kira-studio/internal/terminal"
)

// TerminalService embeds terminal.BoundService because Wails builds binding FQNs from the registered type's package,
// keeping binding names app-local. main.go sets ComposeAgent to ade.Tracker.Compose.
type TerminalService struct {
	*terminal.BoundService
}
