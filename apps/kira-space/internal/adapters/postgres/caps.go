package postgres

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
)

// caps is caps.ts's postgresCaps, literally. adapters.RelationalCaps ( I2-37) is that shared value.
var caps = adapters.RelationalCaps
