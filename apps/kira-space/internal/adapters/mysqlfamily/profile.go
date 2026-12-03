// Package mysqlfamily: database/sql with go-sql-driver/mysql, one *sql.DB per (connection,
// database), SetMaxOpenConns(1), one pinned *sql.Conn.
package mysqlfamily

import (
	"github.com/go-sql-driver/mysql"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// LogFunc is adapters.Deps's Log signature, named locally to avoid importing adapters for one type.
type LogFunc func(level, message string)

// Profile is the per-engine part of the adapter; a field must change observable behaviour.
type Profile struct {
	// Kind is the adapter's own kind, surfaced as Adapter.Kind() and used in log lines.
	Kind string
	// ServerLabel prefixes ConnectInfo.ServerVersion: "MariaDB"/"MySQL".
	ServerLabel string
	// ApplyEngineOptions applies engine-specific connection options, after the shared host/port/
	// user/ssl handling.
	ApplyEngineOptions func(cfg *mysql.Config, resolved model.ResolvedConnectionConfig, log LogFunc)
}
