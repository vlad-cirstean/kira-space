package adeflow_test

import (
	"database/sql"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
)

// dbReads queries the app's database read-only while the backend runs.
type dbReads struct{ app *wireapp.App }

func readDB(app *wireapp.App) dbReads { return dbReads{app} }

func (d dbReads) QueryRow(query string, args ...any) dbRow { return dbRow{d.app, query, args} }

type dbRow struct {
	app   *wireapp.App
	query string
	args  []any
}

func (r dbRow) Scan(dest ...any) error {
	var err error
	r.app.ReadDB(func(db *sql.DB) { err = db.QueryRow(r.query, r.args...).Scan(dest...) })
	return err
}
