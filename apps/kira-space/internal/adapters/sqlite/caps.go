package sqlite

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
)

// caps is the shared RelationalCaps with Cancel true: modernc.org/sqlite has a real sqlite3_interrupt, reached by cancelling
// the adapter-owned per-op driver context (see runOnConn).
var caps = adapters.RelationalCaps
