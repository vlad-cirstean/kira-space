package repos

import (
	"database/sql"

	"github.com/kirathecat/kira-studio/internal/kiraschema"
	"github.com/kirathecat/kira-studio/internal/sqlb"
)

// HostGitOp is one routed git op (`kira-git push|pull|fetch`) a host sent to this desktop.
type HostGitOp struct {
	HostID    string
	RunnerVer string // the runner version whose counter issued OpID
	OpID      uint
	Op        string // "push", "pull" or "fetch"
	RepoID    string
	Branch    string
	State     string // "running", "done" or "blocked"
	Reason    string // git's message of a blocked op
	Replayed  bool   // the op waited in the host's queue while the desktop was away
	CreatedMs int64
	DoneMs    int64
}

// HostGitOpsRepo reads and writes host_git_ops.
type HostGitOpsRepo struct {
	DB      *sql.DB
	Dialect sqlb.Dialect
}

// Put writes an op, or updates the state of one already there; the creation time stays.
func (r *HostGitOpsRepo) Put(o HostGitOp) error {
	t := kiraschema.HostGitOps
	replayed := 0
	if o.Replayed {
		replayed = 1
	}
	ib := r.Dialect.InsertInto(t.Table).
		Cols(t.HostID, t.RunnerVer, t.OpID, t.Op, t.RepoID, t.Branch, t.State, t.Reason, t.Replayed, t.CreatedMs, t.DoneMs).
		Values(o.HostID, o.RunnerVer, o.OpID, o.Op, o.RepoID, o.Branch, o.State, o.Reason, replayed, o.CreatedMs, o.DoneMs)
	sqlb.Upsert(ib, []string{t.HostID, t.RunnerVer, t.OpID}, []string{t.Op, t.RepoID, t.Branch, t.State, t.Reason, t.Replayed, t.DoneMs}, "")
	_, err := sqlb.Exec(r.DB, ib)
	return err
}

// ListByHost returns a host's newest ops first, at most limit.
func (r *HostGitOpsRepo) ListByHost(hostID string, limit int) ([]HostGitOp, error) {
	t := kiraschema.HostGitOps
	sb := r.Dialect.Select(t.HostID, t.RunnerVer, t.OpID, t.Op, t.RepoID, t.Branch, t.State, t.Reason, t.Replayed, t.CreatedMs, t.DoneMs).From(t.Table)
	sb.Where(sb.Equal(t.HostID, hostID)).OrderBy(t.CreatedMs + " DESC").Limit(limit)
	rows, err := sqlb.Query(r.DB, sb)
	if err != nil {
		return nil, err
	}
	defer rows.Close()
	var out []HostGitOp
	for rows.Next() {
		var o HostGitOp
		var replayed int
		if err := rows.Scan(&o.HostID, &o.RunnerVer, &o.OpID, &o.Op, &o.RepoID, &o.Branch, &o.State, &o.Reason, &replayed, &o.CreatedMs, &o.DoneMs); err != nil {
			return nil, err
		}
		o.Replayed = replayed == 1
		out = append(out, o)
	}
	return out, rows.Err()
}
