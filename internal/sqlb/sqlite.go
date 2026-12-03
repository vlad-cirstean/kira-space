package sqlb

import (
	"github.com/huandu/go-sqlbuilder"
)

// Every SQLite-only fragment lives here, with its Postgres counterpart.

const RowID = "rowid"

// OffsetOnly skips n rows with no cap; call after OrderBy. go-sqlbuilder drops OFFSET without LIMIT
// on SQLite, so this emits LIMIT -1 OFFSET n (Postgres: OFFSET n).
func OffsetOnly(d Dialect, sb *sqlbuilder.SelectBuilder, n int) *sqlbuilder.SelectBuilder {
	if d.sqlite() {
		return sb.SQL("LIMIT -1 OFFSET " + sb.Var(n))
	}
	return sb.Offset(n)
}
