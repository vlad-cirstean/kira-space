// Package mysql is the Go analogue of src/engine/adapters/mysql/: the MySQL profile for
// mysqlfamily.Adapter. Everything else lives once in mysqlfamily/.
package mysql

import (
	sqldriver "github.com/go-sql-driver/mysql"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters/mysqlfamily"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// applyEngineOptions does nothing under go-sql-driver/mysql: it requests the RSA public key over plaintext
// whenever caching_sha2_password needs it, with no AllowPublicKeyRetrieval gate, so an option would read
// like a control it is not.
func applyEngineOptions(_ *sqldriver.Config, _ model.ResolvedConnectionConfig, _ mysqlfamily.LogFunc) {
}
