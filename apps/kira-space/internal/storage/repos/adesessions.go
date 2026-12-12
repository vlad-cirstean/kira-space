package repos

import (
	"database/sql"
	"errors"
	"fmt"
	"slices"
	"strings"

	"github.com/huandu/go-sqlbuilder"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/kiraschema"
	"github.com/kirathecat/kira-studio/internal/sqlb"
	"github.com/kirathecat/kira-studio/internal/sqlitex"
)

// adeSessionsSelectColumns is in scan order.
var adeSessionsSelectColumns = []string{
	kiraschema.AdeSessions.ID, kiraschema.AdeSessions.AgentSessionID, kiraschema.AdeSessions.Cwd, kiraschema.AdeSessions.State,
	kiraschema.AdeSessions.TerminalID, kiraschema.AdeSessions.StartedAt, kiraschema.AdeSessions.LastActiveAt,
	kiraschema.AdeSessions.Mode, kiraschema.AdeSessions.TaskID, kiraschema.AdeSessions.BranchID, kiraschema.AdeSessions.StepID,
	kiraschema.AdeSessions.RunID, kiraschema.AdeSessions.Resumes, kiraschema.AdeSessions.Purpose, kiraschema.AdeSessions.Provider,
	kiraschema.AdeSessions.UnseenAt, kiraschema.AdeSessions.Name,
}

func (r *AdeSessionsRepo) selectSessions() *sqlbuilder.SelectBuilder {
	return r.Dialect.Select(adeSessionsSelectColumns...).From(kiraschema.AdeSessions.Table)
}

// AdeSessionsRepo reads and writes `ade_sessions`, every task Claude Code session the app spawned
// or resumed.
type AdeSessionsRepo struct {
	DB      *sql.DB
	Dialect sqlb.Dialect
}

// scanAdeSessionRow scans the select columns, then any extra destinations.
func scanAdeSessionRow(row rowScanner, extra ...any) (model.AdeSession, error) {
	var rec model.AdeSession
	var terminalID sql.NullString
	dest := append([]any{
		&rec.ID, &rec.AgentSessionID, &rec.Cwd,
		&rec.State, &terminalID, &rec.StartedAt, &rec.LastActiveAt,
		&rec.Mode, &rec.TaskID, &rec.BranchID, &rec.StepID, &rec.RunID, &rec.Resumes, &rec.Purpose, &rec.Provider, &rec.UnseenAt, &rec.Name,
	}, extra...)
	if err := row.Scan(dest...); err != nil {
		return model.AdeSession{}, err
	}
	rec.TerminalID = terminalID.String
	return rec, nil
}

// Get reads one row by id, (nil, nil) when not found, as CodeReposRepo.Get does.
func (r *AdeSessionsRepo) Get(id string) (*model.AdeSession, error) {
	sb := r.selectSessions()
	sb.Where(sb.Equal(kiraschema.AdeSessions.ID, id))
	rec, err := adeOne(r.DB, sb, func(row *sql.Row) (*model.AdeSession, error) {
		s, err := scanAdeSessionRow(row)
		if err != nil {
			return nil, err
		}
		return &s, nil
	})
	if err != nil {
		return nil, fmt.Errorf("repos: get ade session %s: %w", id, err)
	}
	return rec, nil
}

// ListTask returns every row, running first then most recently active.
func (r *AdeSessionsRepo) ListTask() ([]model.AdeSession, error) {
	c := kiraschema.AdeSessions
	sb := r.selectSessions()
	sb.OrderBy(c.State+" = "+sb.Var(model.AdeSessionStateRunning)+" DESC", c.LastActiveAt+" DESC", c.ID)
	rows, err := sqlb.Query(r.DB, sb)
	return sqlitex.QueryAll(rows, err, func(rows *sql.Rows) (model.AdeSession, bool, error) {
		rec, err := scanAdeSessionRow(rows)
		return rec, true, err
	})
}

// HasTask reports whether any session row, running or stopped, belongs to the task.
func (r *AdeSessionsRepo) HasTask(taskID string) (bool, error) {
	c := kiraschema.AdeSessions
	n, err := adeCount(r.DB, r.Dialect, c.Table, func(sb *sqlbuilder.SelectBuilder) []string { return []string{sb.Equal(c.TaskID, taskID)} })
	if err != nil {
		return false, fmt.Errorf("repos: count ade sessions of task %s: %w", taskID, err)
	}
	return n > 0, nil
}

// CountRunningHeadless counts headless task sessions still running.
func (r *AdeSessionsRepo) CountRunningHeadless() (int, error) {
	c := kiraschema.AdeSessions
	n, err := adeCount(r.DB, r.Dialect, c.Table, func(sb *sqlbuilder.SelectBuilder) []string {
		return []string{sb.Equal(c.State, model.AdeSessionStateRunning), sb.Equal(c.Mode, model.AdeSessionModeHeadless)}
	})
	if err != nil {
		return 0, fmt.Errorf("repos: count running headless ade sessions: %w", err)
	}
	return n, nil
}

// ListRunningTUI returns the task rows whose interactive terminal is open.
func (r *AdeSessionsRepo) ListRunningTUI() ([]model.AdeSession, error) {
	rows, err := sqlb.Query(r.DB, r.runningTUIQuery())
	return sqlitex.QueryAll(rows, err, func(rows *sql.Rows) (model.AdeSession, bool, error) {
		rec, err := scanAdeSessionRow(rows)
		return rec, true, err
	})
}

func (r *AdeSessionsRepo) runningTUIQuery() *sqlbuilder.SelectBuilder {
	c := kiraschema.AdeSessions
	sb := r.selectSessions()
	return sb.Where(sb.NotEqual(c.TaskID, ""), sb.Equal(c.Mode, model.AdeSessionModeTUI), sb.Equal(c.State, model.AdeSessionStateRunning))
}

// ListRunning returns the task's running sessions of either mode, served by the task_id index.
func (r *AdeSessionsRepo) ListRunning(taskID string) ([]model.AdeSession, error) {
	c := kiraschema.AdeSessions
	sb := r.selectSessions()
	sb.Where(sb.Equal(c.TaskID, taskID), sb.Equal(c.State, model.AdeSessionStateRunning))
	rows, err := sqlb.Query(r.DB, sb)
	return sqlitex.QueryAll(rows, err, func(rows *sql.Rows) (model.AdeSession, bool, error) {
		rec, err := scanAdeSessionRow(rows)
		return rec, true, err
	})
}

func (r *AdeSessionsRepo) insertSession(rec model.AdeSession) *sqlbuilder.InsertBuilder {
	c := kiraschema.AdeSessions
	return r.Dialect.InsertInto(c.Table).Cols(c.ID, c.Mode, c.TaskID, c.BranchID, c.StepID, c.RunID, c.Resumes, c.Purpose,
		c.AgentSessionID, c.Cwd, c.State, c.TerminalID, c.StartedAt, c.LastActiveAt, c.Provider, c.Name).
		Values(rec.ID, rec.Mode, rec.TaskID, rec.BranchID, rec.StepID, rec.RunID, rec.Resumes, rec.Purpose,
			rec.AgentSessionID, rec.Cwd, rec.State, nullableString(rec.TerminalID), rec.StartedAt, rec.LastActiveAt, rec.Provider, rec.Name)
}

// InsertHeadless writes a headless task session row (no terminal).
func (r *AdeSessionsRepo) InsertHeadless(rec model.AdeSession) error {
	if rec.TaskID == "" {
		return fmt.Errorf("repos: insert headless ade session %s: taskId is required", rec.ID)
	}
	if err := rec.Validate(); err != nil {
		return fmt.Errorf("repos: %w", err)
	}
	if _, err := sqlb.Exec(r.DB, r.insertSession(rec)); err != nil {
		return fmt.Errorf("repos: insert headless ade session %s: %w", rec.ID, err)
	}
	return nil
}

// InsertTUI writes a task session row for an interactive Claude Code terminal.
func (r *AdeSessionsRepo) InsertTUI(rec model.AdeSession) error {
	if rec.TaskID == "" || rec.Mode != model.AdeSessionModeTUI {
		return fmt.Errorf("repos: insert tui ade session %s: a tui task row needs taskId and mode tui", rec.ID)
	}
	if err := rec.Validate(); err != nil {
		return fmt.Errorf("repos: %w", err)
	}
	if _, err := sqlb.Exec(r.DB, r.insertSession(rec)); err != nil {
		return fmt.Errorf("repos: insert tui ade session %s: %w", rec.ID, err)
	}
	return nil
}

// ClearPurpose turns a review agent row into a plain stopped session once its cwd is gone.
func (r *AdeSessionsRepo) ClearPurpose(id string) error {
	c := kiraschema.AdeSessions
	ub := r.Dialect.Update(c.Table)
	ub.Set(ub.Assign(c.Purpose, "")).Where(ub.Equal(c.ID, id))
	res, err := sqlb.Exec(r.DB, ub)
	if err != nil {
		return fmt.Errorf("repos: clear ade session purpose %s: %w", id, err)
	}
	return sqlitex.RequireOneRow(res, "ade session "+id)
}

// ReviewAgent returns the task's review agent row, (nil, nil) when it has none.
func (r *AdeSessionsRepo) ReviewAgent(taskID string) (*model.AdeSession, error) {
	c := kiraschema.AdeSessions
	sb := r.selectSessions()
	sb.Where(sb.Equal(c.TaskID, taskID), sb.Equal(c.Purpose, model.AdeSessionPurposeReview))
	rec, err := adeOne(r.DB, sb, func(row *sql.Row) (*model.AdeSession, error) {
		s, err := scanAdeSessionRow(row)
		if err != nil {
			return nil, err
		}
		return &s, nil
	})
	if err != nil {
		return nil, fmt.Errorf("repos: get review agent of task %s: %w", taskID, err)
	}
	return rec, nil
}

// MarkRunning sets state='running' and terminal_id when Tracker.Compose resumes a stopped session.
func (r *AdeSessionsRepo) MarkRunning(id, terminalID string, lastActiveAt int64) error {
	c := kiraschema.AdeSessions
	ub := r.Dialect.Update(c.Table)
	ub.Set(ub.Assign(c.State, model.AdeSessionStateRunning), ub.Assign(c.TerminalID, nullableString(terminalID)),
		ub.Assign(c.LastActiveAt, lastActiveAt)).Where(ub.Equal(c.ID, id))
	res, err := sqlb.Exec(r.DB, ub)
	if err != nil {
		return fmt.Errorf("repos: mark ade session running %s: %w", id, err)
	}
	return sqlitex.RequireOneRow(res, "ade session "+id)
}

// MarkStopped sets state='stopped' and clears terminal_id when Tracker.Reconcile sees the pty gone;
// history stays.
func (r *AdeSessionsRepo) MarkStopped(id string, lastActiveAt int64) error {
	c := kiraschema.AdeSessions
	ub := r.Dialect.Update(c.Table)
	ub.Set(ub.Assign(c.State, model.AdeSessionStateStopped), ub.Assign(c.TerminalID, nil), ub.Assign(c.LastActiveAt, lastActiveAt)).
		Where(ub.Equal(c.ID, id))
	res, err := sqlb.Exec(r.DB, ub)
	if err != nil {
		return fmt.Errorf("repos: mark ade session stopped %s: %w", id, err)
	}
	return sqlitex.RequireOneRow(res, "ade session "+id)
}

// SetUnseen marks the session finished and not yet viewed at the given ms time.
func (r *AdeSessionsRepo) SetUnseen(id string, at int64) error {
	c := kiraschema.AdeSessions
	ub := r.Dialect.Update(c.Table)
	ub.Set(ub.Assign(c.UnseenAt, at)).Where(ub.Equal(c.ID, id))
	res, err := sqlb.Exec(r.DB, ub)
	if err != nil {
		return fmt.Errorf("repos: set ade session unseen %s: %w", id, err)
	}
	return sqlitex.RequireOneRow(res, "ade session "+id)
}

// ClearUnseen marks the session viewed; true when a row changed.
func (r *AdeSessionsRepo) ClearUnseen(id string) (bool, error) {
	c := kiraschema.AdeSessions
	ub := r.Dialect.Update(c.Table)
	ub.Set(ub.Assign(c.UnseenAt, 0)).Where(ub.Equal(c.ID, id), ub.GreaterThan(c.UnseenAt, 0))
	res, err := sqlb.Exec(r.DB, ub)
	if err != nil {
		return false, fmt.Errorf("repos: clear ade session unseen %s: %w", id, err)
	}
	n, err := res.RowsAffected()
	if err != nil {
		return false, fmt.Errorf("repos: clear ade session unseen %s: %w", id, err)
	}
	return n > 0, nil
}

// ClearUnseenOfTask marks every session of the task viewed (archiving dismisses the task).
func (r *AdeSessionsRepo) ClearUnseenOfTask(taskID string) error {
	c := kiraschema.AdeSessions
	ub := r.Dialect.Update(c.Table)
	ub.Set(ub.Assign(c.UnseenAt, 0)).Where(ub.Equal(c.TaskID, taskID), ub.GreaterThan(c.UnseenAt, 0))
	if _, err := sqlb.Exec(r.DB, ub); err != nil {
		return fmt.Errorf("repos: clear unseen of task %s: %w", taskID, err)
	}
	return nil
}

// Delete removes a row — Tracker.Abort's own path for a fresh session whose terminal never opened.
func (r *AdeSessionsRepo) Delete(id string) error {
	c := kiraschema.AdeSessions
	del := r.Dialect.DeleteFrom(c.Table)
	del.Where(del.Equal(c.ID, id))
	res, err := sqlb.Exec(r.DB, del)
	if err != nil {
		return fmt.Errorf("repos: delete ade session %s: %w", id, err)
	}
	return sqlitex.RequireOneRow(res, "ade session "+id)
}

// SetAgentSessionID updates the tracked agent session id, which changes across a /clear, so
// `--resume` gets the right one.
func (r *AdeSessionsRepo) SetAgentSessionID(id, agentSessionID string) error {
	c := kiraschema.AdeSessions
	ub := r.Dialect.Update(c.Table)
	ub.Set(ub.Assign(c.AgentSessionID, agentSessionID)).Where(ub.Equal(c.ID, id))
	res, err := sqlb.Exec(r.DB, ub)
	if err != nil {
		return fmt.Errorf("repos: set ade session agent session id %s: %w", id, err)
	}
	return sqlitex.RequireOneRow(res, "ade session "+id)
}

// ProviderOfAgentSession is the provider id on the newest row of an agent session, "" if none.
func (r *AdeSessionsRepo) ProviderOfAgentSession(agentSessionID string) (string, error) {
	if agentSessionID == "" {
		return "", nil
	}
	var id string
	c := kiraschema.AdeSessions
	sb := r.Dialect.Select(c.Provider).From(c.Table)
	sb.Where(sb.Equal(c.AgentSessionID, agentSessionID)).OrderBy(c.StartedAt + " DESC").Limit(1)
	err := sqlb.QueryRow(r.DB, sb).Scan(&id)
	if err != nil && !errors.Is(err, sql.ErrNoRows) {
		return "", fmt.Errorf("repos: provider of agent session %s: %w", agentSessionID, err)
	}
	return id, nil
}

// AgentSessionIDOwnedExcept reports whether a row other than exceptID holds agentSessionID.
func (r *AdeSessionsRepo) AgentSessionIDOwnedExcept(agentSessionID, exceptID string) (bool, error) {
	c := kiraschema.AdeSessions
	sb := r.Dialect.Select(c.ID).From(c.Table)
	sb.Where(sb.Equal(c.AgentSessionID, agentSessionID), sb.NotEqual(c.ID, exceptID)).Limit(1)
	var found string
	err := sqlb.QueryRow(r.DB, sb).Scan(&found)
	if errors.Is(err, sql.ErrNoRows) {
		return false, nil
	}
	if err != nil {
		return false, fmt.Errorf("repos: agent session owner %s: %w", agentSessionID, err)
	}
	return true, nil
}

// SetLastActive bumps last_active_at alone, for every hook event of a running session, with no row
// re-read.
func (r *AdeSessionsRepo) SetLastActive(id string, lastActiveAt int64) error {
	c := kiraschema.AdeSessions
	ub := r.Dialect.Update(c.Table)
	ub.Set(ub.Assign(c.LastActiveAt, lastActiveAt)).Where(ub.Equal(c.ID, id))
	res, err := sqlb.Exec(r.DB, ub)
	if err != nil {
		return fmt.Errorf("repos: set ade session last active %s: %w", id, err)
	}
	return sqlitex.RequireOneRow(res, "ade session "+id)
}

// StopAllTaskRunning marks every 'running' row 'stopped' and clears terminal_id (boot recovery: no
// previous process survives), except the keep ids, whose agents run on a runner that outlived it.
func (r *AdeSessionsRepo) StopAllTaskRunning(now int64, keep ...string) error {
	c := kiraschema.AdeSessions
	ub := r.Dialect.Update(c.Table)
	// A row running at boot was cut by a crash: flag TUI task rows for restore.
	restore := c.RestorePending + " = CASE WHEN " + c.Mode + " = " + ub.Var(model.AdeSessionModeTUI) + " AND " + c.TaskID +
		" <> " + ub.Var("") + " THEN " + ub.Var(1) + " ELSE " + c.RestorePending + " END"
	ub.Set(ub.Assign(c.State, model.AdeSessionStateStopped), ub.Assign(c.TerminalID, nil), ub.Assign(c.LastActiveAt, now), restore).
		Where(ub.Equal(c.State, model.AdeSessionStateRunning))
	if len(keep) > 0 {
		ids := make([]any, len(keep))
		for i, id := range keep {
			ids[i] = id
		}
		ub.Where(ub.NotIn(c.ID, ids...))
	}
	if _, err := sqlb.Exec(r.DB, ub); err != nil {
		return fmt.Errorf("repos: stop all running task sessions: %w", err)
	}
	return nil
}

// RestoreMark flags a TUI task row for the restore offer; Working means its agent was mid-turn at
// quit.
type RestoreMark struct {
	Session model.AdeSession
	Working bool
}

// MarkRestore flags running TUI rows for restore at next start; marks maps row id to agent-working.
func (r *AdeSessionsRepo) MarkRestore(marks map[string]bool) error {
	if len(marks) == 0 {
		return nil
	}
	c := kiraschema.AdeSessions
	ub := r.Dialect.Update(c.Table)
	working, idle := []any{}, []any{}
	for id, w := range marks {
		if w {
			working = append(working, id)
		} else {
			idle = append(idle, id)
		}
	}
	workingCase := ub.Assign(c.RestoreWorking, 0)
	if len(working) > 0 {
		vars := make([]string, len(working))
		for i, id := range working {
			vars[i] = ub.Var(id)
		}
		workingCase = c.RestoreWorking + " = CASE WHEN " + c.ID + " IN (" + strings.Join(vars, ", ") + ") THEN 1 ELSE 0 END"
	}
	ids := slices.Concat(working, idle)
	ub.Set(ub.Assign(c.RestorePending, 1), workingCase).
		Where(ub.In(c.ID, ids...), ub.Equal(c.State, model.AdeSessionStateRunning), ub.Equal(c.Mode, model.AdeSessionModeTUI))
	if _, err := sqlb.Exec(r.DB, ub); err != nil {
		return fmt.Errorf("repos: mark ade sessions for restore: %w", err)
	}
	return nil
}

// TakeRestoreSessions clears every restore mark and returns the marked rows, oldest start first.
func (r *AdeSessionsRepo) TakeRestoreSessions() ([]RestoreMark, error) {
	c := kiraschema.AdeSessions
	tx, err := r.DB.Begin()
	if err != nil {
		return nil, fmt.Errorf("repos: begin take restore sessions: %w", err)
	}
	defer tx.Rollback() //nolint:errcheck
	sb := r.Dialect.Select(append(append([]string{}, adeSessionsSelectColumns...), c.RestoreWorking)...).From(c.Table)
	sb.Where(sb.Equal(c.RestorePending, 1)).OrderBy(c.StartedAt, c.ID)
	rows, err := sqlb.Query(tx, sb)
	marks, err := sqlitex.QueryAll(rows, err, func(rows *sql.Rows) (RestoreMark, bool, error) {
		var working int
		rec, err := scanAdeSessionRow(rows, &working)
		return RestoreMark{Session: rec, Working: working != 0}, true, err
	})
	if err != nil {
		return nil, fmt.Errorf("repos: read restore sessions: %w", err)
	}
	if len(marks) == 0 {
		return nil, nil
	}
	ub := r.Dialect.Update(c.Table)
	ub.Set(ub.Assign(c.RestorePending, 0), ub.Assign(c.RestoreWorking, 0)).Where(ub.Equal(c.RestorePending, 1))
	if _, err := sqlb.Exec(tx, ub); err != nil {
		return nil, fmt.Errorf("repos: clear restore sessions: %w", err)
	}
	if err := tx.Commit(); err != nil {
		return nil, fmt.Errorf("repos: commit take restore sessions: %w", err)
	}
	return marks, nil
}

func nullableString(s string) any {
	if s == "" {
		return nil
	}
	return s
}

// OrchestratorTasks returns the subset of taskIDs that ever ran an orchestrator: a TUI session with
// no run, step, purpose or name.
func (r *AdeSessionsRepo) OrchestratorTasks(taskIDs []string) (map[string]bool, error) {
	out := map[string]bool{}
	if len(taskIDs) == 0 {
		return out, nil
	}
	c := kiraschema.AdeSessions
	sb := r.Dialect.Select("DISTINCT " + c.TaskID).From(c.Table)
	sb.Where(sb.In(c.TaskID, sqlb.Args(taskIDs)...), sb.Equal(c.Mode, model.AdeSessionModeTUI), sb.Equal(c.RunID, ""),
		sb.Equal(c.StepID, ""), sb.Equal(c.Purpose, ""), sb.Equal(c.Name, ""))
	rows, err := sqlb.Query(r.DB, sb)
	ids, err := sqlitex.QueryAll(rows, err, func(rows *sql.Rows) (string, bool, error) {
		var id string
		err := rows.Scan(&id)
		return id, true, err
	})
	if err != nil {
		return nil, fmt.Errorf("repos: orchestrator tasks: %w", err)
	}
	for _, id := range ids {
		out[id] = true
	}
	return out, nil
}
