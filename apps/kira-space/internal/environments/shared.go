package environments

import (
	"database/sql"
	"errors"
	"fmt"
	"log/slog"

	"github.com/kirathecat/kira-studio/internal/configfs"
	"github.com/kirathecat/kira-studio/internal/sqlb"
)

// The helpers below serve this store and apifiles.Store, which run the same folder-to-table
// projection shape over different tables.

// InTx runs fn in one transaction; label prefixes errors.
func InTx(db *sql.DB, label string, fn func(tx *sql.Tx) error) error {
	tx, err := db.Begin()
	if err != nil {
		return fmt.Errorf("%s: begin: %w", label, err)
	}
	defer func() { _ = tx.Rollback() }()
	if err := fn(tx); err != nil {
		return err
	}
	if err := tx.Commit(); err != nil {
		return fmt.Errorf("%s: commit: %w", label, err)
	}
	return nil
}

// SecretCatalog lists the saved secret names of one owner and the names the secret rows of a
// variable table reference.
func SecretCatalog(db *sql.DB, d sqlb.Dialect, owner interface{ Names() ([]string, error) }, label, table, isSecret, secretRef string) (saved []string, referenced map[string]bool, err error) {
	saved, err = owner.Names()
	if err != nil {
		return nil, nil, fmt.Errorf("%s: list saved secrets: %w", label, err)
	}
	sel := d.Select(secretRef).Distinct().From(table)
	sel.Where(sel.Equal(isSecret, 1), sel.IsNotNull(secretRef))
	rows, err := sqlb.Query(db, sel)
	if err != nil {
		return nil, nil, fmt.Errorf("%s: list referenced secrets: %w", label, err)
	}
	defer rows.Close()
	referenced = map[string]bool{}
	for rows.Next() {
		var n string
		if err := rows.Scan(&n); err != nil {
			return nil, nil, err
		}
		referenced[n] = true
	}
	return saved, referenced, rows.Err()
}

// RowStem reads the file stem of one row; ok is false for a missing row or a row not yet
// projected.
func RowStem(db *sql.DB, d sqlb.Dialect, table, idCol, stemCol, id string) (stem string, ok bool, err error) {
	var s sql.NullString
	sel := d.Select(stemCol).From(table)
	sel.Where(sel.Equal(idCol, id))
	err = sqlb.QueryRow(db, sel).Scan(&s)
	if errors.Is(err, sql.ErrNoRows) || err == nil && !s.Valid {
		return "", false, nil
	}
	return s.String, err == nil, err
}

// StartFolder writes the folder's AGENTS.md and watches it, logging each failure; it returns the
// watch's stop, nil when watching failed.
func StartFolder(label, dir string, writeDocs func() error, onChange func()) func() {
	if err := writeDocs(); err != nil {
		slog.Warn("write AGENTS.md", "scope", "startup", "folder", label, "err", err)
	}
	stop, err := configfs.WatchDir(dir, ".yaml", onChange)
	if err != nil {
		slog.Warn("watch folder", "scope", "startup", "folder", label, "err", err)
		return nil
	}
	return stop
}
