// Package mysql is the Go analogue of src/engine/adapters/mysql/: the MySQL profile for
// mysqlfamily.Adapter. Everything else lives once in mysqlfamily/.
package mysql

import (
	sqldriver "github.com/go-sql-driver/mysql"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters/mysqlfamily"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// applyEngineOptions is a no-op: go-sql-driver requests the RSA key over plaintext with no gate.
func applyEngineOptions(_ *sqldriver.Config, _ model.ResolvedConnectionConfig, _ mysqlfamily.LogFunc) {
}
