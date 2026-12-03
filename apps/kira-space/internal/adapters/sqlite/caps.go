package sqlite

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
)

// caps sets Cancel true: modernc.org/sqlite has a real sqlite3_interrupt, reached by cancelling the
// adapter-owned per-op driver context (adapter.go runOnConn). Matches the other relational engines'
// adapters.RelationalCaps.
var caps = adapters.RelationalCaps
