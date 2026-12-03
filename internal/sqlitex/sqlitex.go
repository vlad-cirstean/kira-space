// Package sqlitex holds the driver-level SQLite mechanics both apps need identically (generalised from each app's
// internal/storage): the DSN pragma string, opening, pinning and permissioning the file, and the forward-only schema_version
// migration runner. Each app's internal/storage keeps its own DB wrapper, embedded *.sql migrations and schema-specific queries.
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

// BuildDSN sets the startup pragmas through the DSN query string, not Exec after Open: modernc.org/sqlite takes pragmas this
// way (see adapters/sqlite/client.go's buildDSN), and every pooled connection then carries them, not just the first.
//
// _auto_vacuum=INCREMENTAL and journal_size_limit are the two deliberate ones, measured against the pinned driver:
//
//   - _auto_vacuum takes effect only on a brand-new database (reads back 2) and is inert on an existing one (reads back 0), so
//     it needs no version gate and never half-converts. INCREMENTAL, not FULL: FULL reorganises pages on every commit, a
//     constant cost on a store that commits on every debounced save, for a rarely wanted reclaim. INCREMENTAL leaves freed
//     pages on the freelist and the reclaim to each app's startup maintenance sweep.
//   - journal_size_limit(4194304) truncates the -wal file after a commit instead of leaving it at its high-water mark
//     (SQLITE_DEFAULT_JOURNAL_SIZE_LIMIT is -1 in the pinned amalgamation). 4 MiB is derived: 1,000 pages
//     (SQLITE_DEFAULT_WAL_AUTOCHECKPOINT) at the 4 KiB default page size is what the WAL reaches between automatic
//     checkpoints, so an ordinary WAL is never truncated. The driver has no _journal_size_limit shorthand; the generic
//     _pragma= list is measured to apply before _journal_mode and read back correctly.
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

// escapeDSNPath percent-encodes the three bytes modernc's sqlite3_open_v2 (opened with
// SQLITE_OPEN_URI) treats as URI syntax rather than literal path bytes: "%" (percent-decoding), "?"
// (starts the query string BuildDSN appends right after path) and "#" (starts a fragment).
func escapeDSNPath(path string) string {
	path = strings.ReplaceAll(path, "%", "%25")
	path = strings.ReplaceAll(path, "?", "%3F")
	path = strings.ReplaceAll(path, "#", "%23")
	return path
}

// The caller's home/logs directory must already exist: Open does not create one, since "where the
// file lives" is each app's kirapaths-based concern.
func Open(path string) (*sql.DB, error) {
	return openDSN(path, BuildDSN(path))
}

// OpenImmediate is Open for a file two processes write: _txlock=immediate makes every
// transaction take the write lock at BEGIN, so a second writer waits on busy_timeout instead of
// failing mid-transaction on a read-to-write upgrade.
func OpenImmediate(path string) (*sql.DB, error) {
	return openDSN(path, BuildDSN(path)+"&_txlock=immediate")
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

// Migration is one forward-only schema step — the same shape both apps' own embedded migration
// packages (storage/migrations, gitreview/migrations) already return from their All() functions.
type Migration struct {
	Version int
	Name    string
	SQL     string
	// The step is followed by PRAGMA foreign_key_check; any violation rolls the whole step back.
	ForeignKeysOff bool
}

// ForeignKeysOffMarker is the first line of a migration file that wants Migration.ForeignKeysOff.
const ForeignKeysOffMarker = "-- kira:foreign-keys off"

// SchemaTooNewError is Migrate's refusal when the database was written by a build with a newer schema: this older binary
// could write a shape it does not understand.
type SchemaTooNewError struct{ Found, Known int }

func (e *SchemaTooNewError) Error() string {
	return fmt.Sprintf(
		"sqlitex: database schema_version (%d) is newer than this build knows about (%d) — "+
			"refusing to run against a downgraded app", e.Found, e.Known,
	)
}

// SchemaTooNew lets a caller recognise the refusal structurally through a duck-typed interface it defines locally, so
// internal/startupfail stays a leaf with no modernc.org/sqlite dependency.
func (e *SchemaTooNewError) SchemaTooNew() (found, known int) { return e.Found, e.Known }

// SchemaTooOldError is Migrate's refusal when the database predates the baseline: the first migration is a full-schema
// baseline, so a stored version between 0 and it has no step forward.
type SchemaTooOldError struct{ Found, Baseline int }

func (e *SchemaTooOldError) Error() string {
	return fmt.Sprintf(
		"sqlitex: database schema_version (%d) predates this build's baseline (%d) — "+
			"open it with the release that wrote the baseline first", e.Found, e.Baseline,
	)
}

// SchemaTooOld is the duck-typed counterpart of SchemaTooNew, for internal/startupfail.
func (e *SchemaTooOldError) SchemaTooOld() (found, baseline int) { return e.Found, e.Baseline }

// Migrate runs the forward-only schema_version runner against db: create schema_version if missing,
// seed it at 0, refuse (SchemaTooNewError) if the stored version is newer than the highest version
// in migrations, refuse (SchemaTooOldError) if it is above 0 and below the lowest migration version
// (the baseline), then apply every pending step in ascending order, one transaction per step,
// recording the new version in the same transaction as the step's own SQL.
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

// applyForeignKeysOff applies one ForeignKeysOff step on a pinned connection and re-enables
// foreign keys on every exit path.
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

// checkForeignKeys fails on the first PRAGMA foreign_key_check violation, naming table, rowid and parent.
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

// RequireOneRow turns an UPDATE/DELETE's RowsAffected() == 0 into a "no such <what>" error — both
// apps' repos packages' own requireOneRow, genericized to one shared copy.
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
