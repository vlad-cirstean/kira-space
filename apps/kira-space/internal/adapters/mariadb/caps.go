package mariadb

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
)

// caps is mariadbCaps; RelationalCaps is the shared value, declared per engine for future
// divergence.
var caps = adapters.RelationalCaps
