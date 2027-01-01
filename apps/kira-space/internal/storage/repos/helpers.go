package repos

import (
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
