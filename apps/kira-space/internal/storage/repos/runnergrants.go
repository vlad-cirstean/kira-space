package repos

import (
	"database/sql"

	"github.com/kirathecat/kira-studio/internal/kiraschema"
	"github.com/kirathecat/kira-studio/internal/sqlb"
	"github.com/kirathecat/kira-studio/internal/tokenauth"
)

// RunnerGrantsRepo reads and writes runner_grants. It satisfies tokenauth.Store.
type RunnerGrantsRepo struct {
	DB      *sql.DB
	Dialect sqlb.Dialect
}

var _ tokenauth.Store = (*RunnerGrantsRepo)(nil)

// Put stores a grant; the same session, kind and hash replaces the earlier one.
func (r *RunnerGrantsRepo) Put(g tokenauth.Persisted) error {
	t := kiraschema.RunnerGrants
	ib := r.Dialect.InsertInto(t.Table).Cols(t.SessionID, t.Kind, t.TokenHash, t.Salt, t.GrantJSON).
		Values(g.Session, g.Kind, g.Hash, g.Salt, string(g.Grant))
	sqlb.Upsert(ib, []string{t.SessionID, t.Kind, t.TokenHash}, []string{t.Salt, t.GrantJSON}, "")
	_, err := sqlb.Exec(r.DB, ib)
	return err
}

// Delete drops one grant.
func (r *RunnerGrantsRepo) Delete(session, kind string, hash []byte) error {
	t := kiraschema.RunnerGrants
	db := r.Dialect.DeleteFrom(t.Table)
	db.Where(db.Equal(t.SessionID, session), db.Equal(t.Kind, kind), db.Equal(t.TokenHash, hash))
	_, err := sqlb.Exec(r.DB, db)
	return err
}

// List returns the session's grants of kind, oldest first.
func (r *RunnerGrantsRepo) List(session, kind string) ([]tokenauth.Persisted, error) {
	t := kiraschema.RunnerGrants
	sb := r.Dialect.Select(t.TokenHash, t.Salt, t.GrantJSON).From(t.Table)
	sb.Where(sb.Equal(t.SessionID, session), sb.Equal(t.Kind, kind)).OrderBy(sqlb.RowID) // insert order; Put's upsert keeps the row
	rows, err := sqlb.Query(r.DB, sb)
	if err != nil {
		return nil, err
	}
	defer rows.Close()
	var out []tokenauth.Persisted
	for rows.Next() {
		g := tokenauth.Persisted{Session: session, Kind: kind}
		var js string
		if err := rows.Scan(&g.Hash, &g.Salt, &js); err != nil {
			return nil, err
		}
		g.Grant = []byte(js)
		out = append(out, g)
	}
	return out, rows.Err()
}

// Prune drops the grants of every session not in keep.
func (r *RunnerGrantsRepo) Prune(keep []string) error { return r.prune(keep) }

// PruneKind is Prune for the grants of one kind.
func (r *RunnerGrantsRepo) PruneKind(kind string, keep []string) error { return r.prune(keep, kind) }

func (r *RunnerGrantsRepo) prune(keep []string, kinds ...string) error {
	t := kiraschema.RunnerGrants
	db := r.Dialect.DeleteFrom(t.Table)
	if len(keep) > 0 {
		db.Where(db.NotIn(t.SessionID, anyArgs(keep)...))
	}
	if len(kinds) > 0 {
		db.Where(db.In(t.Kind, anyArgs(kinds)...))
	}
	_, err := sqlb.Exec(r.DB, db)
	return err
}
