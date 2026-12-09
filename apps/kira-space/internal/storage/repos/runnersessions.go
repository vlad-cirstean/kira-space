package repos

import (
	"database/sql"
	"errors"

	"github.com/kirathecat/kira-studio/internal/kiraschema"
	"github.com/kirathecat/kira-studio/internal/sqlb"
)

// RunnerSession is one session a kira-runner holds for the desktop.
type RunnerSession struct {
	SessionID string
	HostID    string
	RunnerVer string
	Kind      string // "pty" or "pipe"
	Owner     string // terminal or run id
	LastSeq   uint64
}

// RunnerSessionsRepo reads and writes runner_sessions. It satisfies the runner client's SeqStore.
type RunnerSessionsRepo struct {
	DB      *sql.DB
	Dialect sqlb.Dialect
}

// Put registers a session. An existing row keeps its last_seq, so a retried spawn never rewinds.
func (r *RunnerSessionsRepo) Put(s RunnerSession) error {
	t := kiraschema.RunnerSessions
	ib := r.Dialect.InsertInto(t.Table).Cols(t.SessionID, t.HostID, t.RunnerVer, t.Kind, t.Owner, t.LastSeq).
		Values(s.SessionID, s.HostID, s.RunnerVer, s.Kind, s.Owner, 0)
	sqlb.Upsert(ib, []string{t.SessionID}, []string{t.HostID, t.RunnerVer, t.Kind, t.Owner}, "")
	_, err := sqlb.Exec(r.DB, ib)
	return err
}

// LastSeq is the highest applied seq; an unknown session reads 0.
func (r *RunnerSessionsRepo) LastSeq(session string) (uint64, error) {
	t := kiraschema.RunnerSessions
	sb := r.Dialect.Select(t.LastSeq).From(t.Table)
	sb.Where(sb.Equal(t.SessionID, session))
	var seq uint64
	err := sqlb.QueryRow(r.DB, sb).Scan(&seq)
	if errors.Is(err, sql.ErrNoRows) {
		return 0, nil
	}
	return seq, err
}

// SetLastSeq raises last_seq; a lower value is ignored, so seq never moves back.
func (r *RunnerSessionsRepo) SetLastSeq(session string, seq uint64) error {
	t := kiraschema.RunnerSessions
	ub := r.Dialect.Update(t.Table)
	ub.Set(ub.Assign(t.LastSeq, seq)).Where(ub.Equal(t.SessionID, session), ub.LessThan(t.LastSeq, seq))
	_, err := sqlb.Exec(r.DB, ub)
	return err
}

// ListByHost returns a host's sessions, ordered by id.
func (r *RunnerSessionsRepo) ListByHost(hostID string) ([]RunnerSession, error) {
	t := kiraschema.RunnerSessions
	sb := r.Dialect.Select(t.SessionID, t.HostID, t.RunnerVer, t.Kind, t.Owner, t.LastSeq).From(t.Table)
	sb.Where(sb.Equal(t.HostID, hostID)).OrderBy(t.SessionID)
	rows, err := sqlb.Query(r.DB, sb)
	if err != nil {
		return nil, err
	}
	defer rows.Close()
	var out []RunnerSession
	for rows.Next() {
		var s RunnerSession
		if err := rows.Scan(&s.SessionID, &s.HostID, &s.RunnerVer, &s.Kind, &s.Owner, &s.LastSeq); err != nil {
			return nil, err
		}
		out = append(out, s)
	}
	return out, rows.Err()
}

// Delete drops a session row, after the exit was applied and the runner forgot the session.
func (r *RunnerSessionsRepo) Delete(session string) error {
	t := kiraschema.RunnerSessions
	db := r.Dialect.DeleteFrom(t.Table)
	db.Where(db.Equal(t.SessionID, session))
	_, err := sqlb.Exec(r.DB, db)
	return err
}

// HostIDs lists the hosts that own at least one session row.
func (r *RunnerSessionsRepo) HostIDs() ([]string, error) {
	t := kiraschema.RunnerSessions
	sb := r.Dialect.Select(t.HostID).Distinct().From(t.Table).OrderBy(t.HostID)
	rows, err := sqlb.Query(r.DB, sb)
	if err != nil {
		return nil, err
	}
	defer rows.Close()
	var out []string
	for rows.Next() {
		var id string
		if err := rows.Scan(&id); err != nil {
			return nil, err
		}
		out = append(out, id)
	}
	return out, rows.Err()
}

// HostOf is the host that owns session's row; ok is false when the session has none.
func (r *RunnerSessionsRepo) HostOf(session string) (hostID string, ok bool, err error) {
	t := kiraschema.RunnerSessions
	sb := r.Dialect.Select(t.HostID).From(t.Table)
	sb.Where(sb.Equal(t.SessionID, session))
	err = sqlb.QueryRow(r.DB, sb).Scan(&hostID)
	if errors.Is(err, sql.ErrNoRows) {
		return "", false, nil
	}
	return hostID, err == nil, err
}
