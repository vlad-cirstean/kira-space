// Package datastore owns data.db, the file of the Go block's rows, with its own numbered schema.
// One program at a time opens it: the caller holds the home's data lock.
package datastore

import (
	"database/sql"
	"embed"
	"fmt"
	"path/filepath"

	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/sqlitex"
)

// File is the database's name in the home.
const File = "data.db"

//go:embed migrations/*.sql
var files embed.FS

var steps = []sqlitex.MigrationSource{
	{Version: 1, Name: "data_baseline", File: "migrations/0001_data_baseline.sql"},
}

// Open creates home and the 0600 database if missing and runs the pending steps. A database of a
// newer build is refused with a *sqlitex.SchemaTooNewError.
func Open(home string) (*sql.DB, error) {
	if err := fileservice.HostPrivate().MkdirAll(home); err != nil {
		return nil, fmt.Errorf("datastore: %w", err)
	}
	migrations, err := sqlitex.LoadMigrations(files, steps)
	if err != nil {
		return nil, fmt.Errorf("datastore: load steps: %w", err)
	}
	db, err := sqlitex.Open(filepath.Join(home, File))
	if err != nil {
		return nil, fmt.Errorf("datastore: %w", err)
	}
	if err := sqlitex.Migrate(db, migrations); err != nil {
		_ = db.Close()
		return nil, err
	}
	return db, nil
}
