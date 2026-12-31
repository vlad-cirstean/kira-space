// Package sqlitex holds the driver-level SQLite mechanics both apps share: DSN pragmas, opening and
// permissioning the file, and the forward-only schema_version migration runner.
package sqlitex

import (
	"context"
	"database/sql"
	"fmt"
	"net/url"
	"os"
	"strings"

	_ "modernc.org/sqlite"
)

// BuildDSN sets pragmas in the DSN query string so every pooled connection carries them
// (modernc.org/sqlite). _auto_vacuum=INCREMENTAL applies only to a new database; FULL reorganises
// pages on every commit, a constant cost for a store committing each debounced save.
//
// journal_size_limit(4194304) truncates the -wal after a commit: 1,000 pages at 4 KiB is what the
// WAL reaches between automatic checkpoints, so an ordinary WAL is never truncated.
func BuildDSN(path string) string {
	q := url.Values{}
	q.Set("_busy_timeout", "5000")
	q.Set("_foreign_keys", "1")
	q.Set("_auto_vacuum", "INCREMENTAL")
	q.Set("_pragma", "journal_size_limit(4194304)")
	q.Set("_journal_mode", "WAL")
	q.Set("_synchronous", "NORMAL")
	return "file:" + escapeDSNPath(path) + "?" + q.Encode()
}

// escapeDSNPath percent-encodes the three bytes modernc's SQLITE_OPEN_URI treats as URI syntax:
// "%", "?" (starts BuildDSN's query) and "#".
func escapeDSNPath(path string) string {
	path = strings.ReplaceAll(path, "%", "%25")
	path = strings.ReplaceAll(path, "?", "%3F")
	path = strings.ReplaceAll(path, "#", "%23")
	return path
}

// The home or logs directory must already exist: Open does not create it, since location is each
// app's kirapaths concern.
func Open(path string) (*sql.DB, error) {
	return openDSN(path, BuildDSN(path))
}

// OpenReadOnly opens an existing database for reading beside the process that writes it: no pragma
// that writes, no permission change.
func OpenReadOnly(path string) (*sql.DB, error) {
	db, err := sql.Open("sqlite", "file:"+escapeDSNPath(path)+"?mode=ro&_busy_timeout=5000")
	if err != nil {
		return nil, fmt.Errorf("sqlitex: open %s: %w", path, err)
	}
	db.SetMaxOpenConns(1)
	if err := db.Ping(); err != nil {
		_ = db.Close()
		return nil, fmt.Errorf("sqlitex: open %s: %w", path, err)
	}
	return db, nil
}

func openDSN(path, dsn string) (*sql.DB, error) {
	db, err := sql.Open("sqlite", dsn)
	if err != nil {
		return nil, fmt.Errorf("sqlitex: open %s: %w", path, err)
	}
	db.SetMaxOpenConns(1)

	if err := db.Ping(); err != nil {
		_ = db.Close()
		return nil, fmt.Errorf("sqlitex: open %s: %w", path, err)
	}

	if err := os.Chmod(path, 0o600); err != nil {
		_ = db.Close()
		return nil, fmt.Errorf("sqlitex: chmod %s: %w", path, err)
	}

	return db, nil
}

// Migration is one forward-only schema step, the shape both apps' migration packages return from
// All().
type Migration struct {
	Version int
	Name    string
	SQL     string
	// The step is followed by PRAGMA foreign_key_check; a violation rolls it back.
	ForeignKeysOff bool
}

const ForeignKeysOffMarker = "-- kira:foreign-keys off"

// SchemaTooNewError is Migrate's refusal of a database from a newer build: this binary could write
// a shape it does not understand.
type SchemaTooNewError struct{ Found, Known int }

func (e *SchemaTooNewError) Error() string {
	return fmt.Sprintf(
		"sqlitex: database schema_version (%d) is newer than this build knows about (%d) — "+
			"refusing to run against a downgraded app", e.Found, e.Known,
	)
}

// SchemaTooNew lets a caller recognise the refusal through a locally defined duck-typed interface,
// keeping internal/startupfail free of modernc.org/sqlite.
func (e *SchemaTooNewError) SchemaTooNew() (found, known int) { return e.Found, e.Known }

// SchemaTooOldError is Migrate's refusal of a database below the baseline, which has no step
// forward.
type SchemaTooOldError struct{ Found, Baseline int }

func (e *SchemaTooOldError) Error() string {
	return fmt.Sprintf(
		"sqlitex: database schema_version (%d) predates this build's baseline (%d) — "+
			"open it with the release that wrote the baseline first", e.Found, e.Baseline,
	)
}

func (e *SchemaTooOldError) SchemaTooOld() (found, baseline int) { return e.Found, e.Baseline }

// Migrate applies pending schema_version steps in order, one transaction each; a newer or
// below-baseline database is refused.
func Migrate(db *sql.DB, migrations []Migration) error {
	if _, err := db.Exec(`CREATE TABLE IF NOT EXISTS schema_version (version INTEGER NOT NULL)`); err != nil {
		return fmt.Errorf("sqlitex: create schema_version: %w", err)
	}

	var current int
	row := db.QueryRow(`SELECT version FROM schema_version LIMIT 1`)
	switch err := row.Scan(&current); err {
	case sql.ErrNoRows:
		if _, err := db.Exec(`INSERT INTO schema_version (version) VALUES (0)`); err != nil {
			return fmt.Errorf("sqlitex: seed schema_version: %w", err)
		}
		current = 0
	case nil:
		// current already populated by Scan.
	default:
		return fmt.Errorf("sqlitex: read schema_version: %w", err)
	}

	var maxVersion int
	baseline := 0
	for i, m := range migrations {
		if m.Version > maxVersion {
			maxVersion = m.Version
		}
		if i == 0 || m.Version < baseline {
			baseline = m.Version
		}
	}
	if current > maxVersion {
		return &SchemaTooNewError{Found: current, Known: maxVersion}
	}
	if current > 0 && current < baseline {
		return &SchemaTooOldError{Found: current, Baseline: baseline}
	}

	for _, m := range migrations {
		if m.Version <= current {
			continue
		}
		if m.ForeignKeysOff {
			if err := applyForeignKeysOff(db, m); err != nil {
				return err
			}
			continue
		}
		tx, err := db.Begin()
		if err != nil {
			return fmt.Errorf("sqlitex: begin migration %s: %w", m.Name, err)
		}
		if _, err := tx.Exec(m.SQL); err != nil {
			_ = tx.Rollback()
			return fmt.Errorf("sqlitex: apply migration %s: %w", m.Name, err)
		}
		if _, err := tx.Exec(`UPDATE schema_version SET version = ?`, m.Version); err != nil {
			_ = tx.Rollback()
			return fmt.Errorf("sqlitex: record migration %s: %w", m.Name, err)
		}
		if err := tx.Commit(); err != nil {
			return fmt.Errorf("sqlitex: commit migration %s: %w", m.Name, err)
		}
	}
	return nil
}

// applyForeignKeysOff applies one ForeignKeysOff step on a pinned connection and re-enables foreign
// keys on every exit path.
func applyForeignKeysOff(db *sql.DB, m Migration) (err error) {
	ctx := context.Background()
	conn, err := db.Conn(ctx)
	if err != nil {
		return fmt.Errorf("sqlitex: pin connection for migration %s: %w", m.Name, err)
	}
	defer func() {
		if _, ferr := conn.ExecContext(ctx, `PRAGMA foreign_keys = ON`); ferr != nil && err == nil {
			err = fmt.Errorf("sqlitex: re-enable foreign keys after migration %s: %w", m.Name, ferr)
		}
		_ = conn.Close()
	}()
	if _, err := conn.ExecContext(ctx, `PRAGMA foreign_keys = OFF`); err != nil {
		return fmt.Errorf("sqlitex: disable foreign keys for migration %s: %w", m.Name, err)
	}
	tx, err := conn.BeginTx(ctx, nil)
	if err != nil {
		return fmt.Errorf("sqlitex: begin migration %s: %w", m.Name, err)
	}
	if _, err := tx.Exec(m.SQL); err != nil {
		_ = tx.Rollback()
		return fmt.Errorf("sqlitex: apply migration %s: %w", m.Name, err)
	}
	if err := checkForeignKeys(tx); err != nil {
		_ = tx.Rollback()
		return fmt.Errorf("sqlitex: migration %s: %w", m.Name, err)
	}
	if _, err := tx.Exec(`UPDATE schema_version SET version = ?`, m.Version); err != nil {
		_ = tx.Rollback()
		return fmt.Errorf("sqlitex: record migration %s: %w", m.Name, err)
	}
	if err := tx.Commit(); err != nil {
		return fmt.Errorf("sqlitex: commit migration %s: %w", m.Name, err)
	}
	return nil
}

// checkForeignKeys fails on the first foreign_key_check violation, naming table, rowid and parent.
func checkForeignKeys(tx *sql.Tx) error {
	rows, err := tx.Query(`PRAGMA foreign_key_check`)
	if err != nil {
		return fmt.Errorf("foreign_key_check: %w", err)
	}
	defer rows.Close()
	if rows.Next() {
		var table, parent string
		var rowid sql.NullInt64
		var fkid int
		if err := rows.Scan(&table, &rowid, &parent, &fkid); err != nil {
			return fmt.Errorf("foreign_key_check scan: %w", err)
		}
		return fmt.Errorf("foreign key violation: table %s rowid %d references missing %s", table, rowid.Int64, parent)
	}
	return rows.Err()
}

// RequireOneRow turns an UPDATE or DELETE with RowsAffected() == 0 into a "no such <what>" error.
func RequireOneRow(res sql.Result, what string) error {
	n, err := res.RowsAffected()
	if err != nil {
		return fmt.Errorf("sqlitex: rows affected: %w", err)
	}
	if n == 0 {
		return fmt.Errorf("sqlitex: no %s", what)
	}
	return nil
}
