// Package mariadb is the Go analogue of src/engine/adapters/mariadb/: the MariaDB profile for
// mysqlfamily.Adapter. Everything else lives once in mysqlfamily/.
package mariadb

import (
	"github.com/go-sql-driver/mysql"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters/mysqlfamily"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// applyEngineOptions is a no-op: MariaDB has no auth plugin needing an engine-specific option.
func applyEngineOptions(_ *mysql.Config, _ model.ResolvedConnectionConfig, _ mysqlfamily.LogFunc) {}
