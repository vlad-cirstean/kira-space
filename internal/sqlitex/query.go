package sqlitex

import (
	"database/sql"
	"errors"
	"fmt"
)

// Queryer is satisfied by *sql.DB and *sql.Tx, so QueryOne runs standalone or inside a caller's
// transaction.
type Queryer interface {
	QueryRow(query string, args ...any) *sql.Row
}

// QueryAll drains rows (or reports queryErr) via scan into a []T; scan's keep false drops a row
// without error.
func QueryAll[T any](rows *sql.Rows, queryErr error, scan func(*sql.Rows) (v T, keep bool, err error)) ([]T, error) {
	if queryErr != nil {
		return nil, fmt.Errorf("sqlitex: query: %w", queryErr)
	}
	defer rows.Close()

	out := []T{}
	for rows.Next() {
		v, keep, err := scan(rows)
		if err != nil {
			return nil, fmt.Errorf("sqlitex: scan: %w", err)
		}
		if keep {
			out = append(out, v)
		}
	}
	if err := rows.Err(); err != nil {
		return nil, fmt.Errorf("sqlitex: rows: %w", err)
	}
	return out, nil
}

// Any other error is returned as-is: the caller wraps it in its own message.
func QueryOne[T any](q Queryer, scan func(*sql.Row) (*T, error), query string, args ...any) (*T, error) {
	v, err := scan(q.QueryRow(query, args...))
	if err != nil {
		if errors.Is(err, sql.ErrNoRows) {
			return nil, nil
		}
		return nil, err
	}
	return v, nil
}
