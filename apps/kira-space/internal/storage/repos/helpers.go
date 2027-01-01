package repos

import (
	"fmt"

	"github.com/huandu/go-sqlbuilder"

	"github.com/kirathecat/kira-studio/internal/sqlb"
)

// rowScanner is the shared Scan surface of *sql.Row and *sql.Rows, so one scan function serves
// QueryRow and row loops.
type rowScanner interface {
	Scan(dest ...any) error
}

func countRows(q sqlb.Querier, d sqlb.Dialect, table string, where func(sb *sqlbuilder.SelectBuilder) []string) (int, error) {
	sb := d.Select("COUNT(*)").From(table)
	if where != nil {
		sb.Where(where(sb)...)
	}
	var n int
	err := sqlb.QueryRow(q, sb).Scan(&n)
	return n, err
}

func boolInt(b bool) int {
	if b {
		return 1
	}
	return 0
}

func nullableString(s string) any {
	if s == "" {
		return nil
	}
	return s
}

// anyArgs turns ids into the arguments of an IN list.
func anyArgs(ids []string) []any {
	out := make([]any, len(ids))
	for i, id := range ids {
		out[i] = id
	}
	return out
}

// queryIDs reads a one-column query of ids.
func queryIDs(q sqlb.Querier, sb sqlbuilder.Builder, scope string) ([]string, error) {
	rows, err := sqlb.Query(q, sb)
	if err != nil {
		return nil, fmt.Errorf("repos/%s: query ids: %w", scope, err)
	}
	defer rows.Close()
	var out []string
	for rows.Next() {
		var id string
		if err := rows.Scan(&id); err != nil {
			return nil, fmt.Errorf("repos/%s: scan id: %w", scope, err)
		}
		out = append(out, id)
	}
	if err := rows.Err(); err != nil {
		return nil, fmt.Errorf("repos/%s: ids: %w", scope, err)
	}
	return out, nil
}
