package bridge

import (
	"github.com/kirathecat/kira-studio/internal/terminal"
)

// TerminalService embeds internal/terminal.BoundService because Wails builds binding FQNs from the
// registered type's package, keeping binding names app-local. main.go sets ComposeAgent to
// ade.Tracker.Compose so agent launches are composed and tracked.
type TerminalService struct {
	*terminal.BoundService
}
