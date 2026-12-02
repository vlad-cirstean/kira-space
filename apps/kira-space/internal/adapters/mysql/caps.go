package mysql

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
)

// caps is caps.ts's mysqlCaps — identical values to mariadbCaps. adapters.RelationalCaps ( I2-37)
// is that shared value.
var caps = adapters.RelationalCaps
