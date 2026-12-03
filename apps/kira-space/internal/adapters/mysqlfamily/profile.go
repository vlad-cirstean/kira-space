// Package mysqlfamily mirrors src/engine/adapters/mysql-family/: database/sql with go-sql-driver/mysql, one
// *sql.DB per (connection, database) with SetMaxOpenConns(1) and one pinned *sql.Conn. index.ts is
// adapter.go.
package mysqlfamily

import (
	"github.com/go-sql-driver/mysql"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// LogFunc is adapters.Deps's own Log signature, named locally so profile.go need not import
// the adapters package just for this one type.
type LogFunc func(level, message string)

// Profile is profile.ts's MysqlFamilyProfile; a field must change observable behaviour. MySQL's
// ApplyEngineOptions is empty (see mysql/profile.go).
type Profile struct {
	// Kind is the adapter's own kind, surfaced as Adapter.Kind() and used in log lines.
	Kind string
	// ServerLabel prefixes ConnectInfo.ServerVersion: "MariaDB"/"MySQL".
	ServerLabel string
	// ApplyEngineOptions applies engine-specific connection options, after the shared host/port/
	// user/ssl handling.
	ApplyEngineOptions func(cfg *mysql.Config, resolved model.ResolvedConnectionConfig, log LogFunc)
}
