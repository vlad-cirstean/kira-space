package repos

import (
	"database/sql"
	"fmt"

	"github.com/huandu/go-sqlbuilder"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/kiraschema"
	"github.com/kirathecat/kira-studio/internal/sqlb"
	"github.com/kirathecat/kira-studio/internal/sqlitex"
)

var eventCols = []string{
	kiraschema.AdeTaskEvents.ID, kiraschema.AdeTaskEvents.TaskID, kiraschema.AdeTaskEvents.At,
	kiraschema.AdeTaskEvents.Kind, kiraschema.AdeTaskEvents.ActorRole, kiraschema.AdeTaskEvents.ActorSession,
	kiraschema.AdeTaskEvents.ActorName, kiraschema.AdeTaskEvents.Data, "COALESCE(" + kiraschema.AdeTaskEvents.DeliveredAt + ", 0)",
}

func (r *AdeTaskRepo) selectEvents() *sqlbuilder.SelectBuilder {
	return r.Dialect.Select(eventCols...).From(kiraschema.AdeTaskEvents.Table)
}

func (r *AdeTaskRepo) queryEvents(b sqlb.Builder) ([]model.AdeTaskEvent, error) {
	rows, err := sqlb.Query(r.DB, b)
	return sqlitex.QueryAll(rows, err, func(rows *sql.Rows) (model.AdeTaskEvent, bool, error) {
		var e model.AdeTaskEvent
		err := rows.Scan(&e.ID, &e.TaskID, &e.At, &e.Kind, &e.ActorRole, &e.ActorSession, &e.ActorName, &e.Data, &e.DeliveredAt)
		return e, true, err
	})
}

// AppendEvent stores one timeline event. A message with DeliveredAt 0 stays undelivered.
func (r *AdeTaskRepo) AppendEvent(e model.AdeTaskEvent) error {
	c := kiraschema.AdeTaskEvents
	var delivered any
	if e.DeliveredAt > 0 {
		delivered = e.DeliveredAt
	}
	ib := r.Dialect.InsertInto(c.Table).
		Cols(c.ID, c.TaskID, c.At, c.Kind, c.ActorRole, c.ActorSession, c.ActorName, c.Data, c.DeliveredAt).
		Values(e.ID, e.TaskID, e.At, e.Kind, e.ActorRole, e.ActorSession, e.ActorName, e.Data, delivered)
	if _, err := sqlb.Exec(r.DB, ib); err != nil {
		return fmt.Errorf("repos: append event %s %s: %w", e.TaskID, e.Kind, err)
	}
	return nil
}

// Events lists the task's events, oldest first.
func (r *AdeTaskRepo) Events(taskID string) ([]model.AdeTaskEvent, error) {
	c := kiraschema.AdeTaskEvents
	sb := r.selectEvents()
	sb.Where(sb.Equal(c.TaskID, taskID)).OrderBy(c.At, sqlb.RowID)
	return r.queryEvents(sb)
}

func (r *AdeTaskRepo) latestEventQuery(taskID string) *sqlbuilder.SelectBuilder {
	c := kiraschema.AdeTaskEvents
	sb := r.selectEvents()
	sb.Where(sb.Equal(c.TaskID, taskID)).OrderBy(c.At+" DESC", sqlb.RowID+" DESC").Limit(1)
	return sb
}

// LatestEvent returns the task's newest event; false when it has none.
func (r *AdeTaskRepo) LatestEvent(taskID string) (model.AdeTaskEvent, bool, error) {
	evs, err := r.queryEvents(r.latestEventQuery(taskID))
	if err != nil || len(evs) == 0 {
		return model.AdeTaskEvent{}, false, err
	}
	return evs[0], true, nil
}

// EventsOf lists, per task, its events of the given kinds, oldest first; one query for all tasks.
func (r *AdeTaskRepo) EventsOf(taskIDs, kinds []string) (map[string][]model.AdeTaskEvent, error) {
	out := map[string][]model.AdeTaskEvent{}
	if len(taskIDs) == 0 || len(kinds) == 0 {
		return out, nil
	}
	c := kiraschema.AdeTaskEvents
	sb := r.selectEvents()
	sb.Where(sb.In(c.TaskID, sqlb.Args(taskIDs)...), sb.In(c.Kind, sqlb.Args(kinds)...)).OrderBy(c.TaskID, c.At, sqlb.RowID)
	rows, err := r.queryEvents(sb)
	if err != nil {
		return nil, fmt.Errorf("repos: events of tasks: %w", err)
	}
	for _, e := range rows {
		out[e.TaskID] = append(out[e.TaskID], e)
	}
	return out, nil
}

// UndeliveredMessages lists the task's messages to `to` that no session has received, oldest first.
func (r *AdeTaskRepo) UndeliveredMessages(taskID, to string) ([]model.AdeTaskEvent, error) {
	c := kiraschema.AdeTaskEvents
	sb := r.selectEvents()
	sb.Where(sb.Equal(c.TaskID, taskID), sb.Equal(c.Kind, model.AdeEventMessage), c.DeliveredAt+" IS NULL",
		"json_extract("+c.Data+", '$.to') = "+sb.Var(to)).OrderBy(c.At, sqlb.RowID)
	return r.queryEvents(sb)
}

// MarkDelivered stamps the messages as received at `at`.
func (r *AdeTaskRepo) MarkDelivered(ids []string, at int64) error {
	if len(ids) == 0 {
		return nil
	}
	c := kiraschema.AdeTaskEvents
	ub := r.Dialect.Update(c.Table)
	ub.Set(ub.Assign(c.DeliveredAt, at)).Where(ub.In(c.ID, sqlb.Args(ids)...), c.DeliveredAt+" IS NULL")
	if _, err := sqlb.Exec(r.DB, ub); err != nil {
		return fmt.Errorf("repos: mark delivered: %w", err)
	}
	return nil
}

// MarkUndelivered clears the delivery stamp of messages a launch took but never ran.
func (r *AdeTaskRepo) MarkUndelivered(ids []string) error {
	if len(ids) == 0 {
		return nil
	}
	c := kiraschema.AdeTaskEvents
	ub := r.Dialect.Update(c.Table)
	ub.Set(ub.Assign(c.DeliveredAt, nil)).Where(ub.In(c.ID, sqlb.Args(ids)...))
	if _, err := sqlb.Exec(r.DB, ub); err != nil {
		return fmt.Errorf("repos: mark undelivered: %w", err)
	}
	return nil
}

// standing lists the events of kind (and extra, a SQL condition on alias m) with no later event by
// the orchestrator or the user in the same task, oldest first; one query for all tasks.
func (r *AdeTaskRepo) standing(taskIDs []string, kind, extra string) ([]model.AdeTaskEvent, error) {
	if len(taskIDs) == 0 {
		return nil, nil
	}
	c := kiraschema.AdeTaskEvents
	sb := r.Dialect.Select(eventCols...).From(c.Table + " m")
	sb.Where(sb.In("m."+c.TaskID, sqlb.Args(taskIDs)...), sb.Equal("m."+c.Kind, kind),
		"NOT EXISTS (SELECT 1 FROM "+c.Table+" e WHERE e."+c.TaskID+" = m."+c.TaskID+" AND e."+sqlb.RowID+" > m."+sqlb.RowID+
			" AND e."+c.ActorRole+" IN ('"+model.AdeActorOrchestrator+"', '"+model.AdeActorUser+"'))")
	if extra != "" {
		sb.Where(extra)
	}
	sb.OrderBy("m."+c.At, "m."+sqlb.RowID)
	return r.queryEvents(sb)
}

// NeedsYou returns the subset of taskIDs whose latest message to the user has no later event by the
// orchestrator or the user.
func (r *AdeTaskRepo) NeedsYou(taskIDs []string) (map[string]bool, error) {
	out := map[string]bool{}
	evs, err := r.standing(taskIDs, model.AdeEventMessage,
		"json_extract(m."+kiraschema.AdeTaskEvents.Data+", '$.to') = 'user'")
	if err != nil {
		return nil, fmt.Errorf("repos: needs you: %w", err)
	}
	for _, e := range evs {
		out[e.TaskID] = true
	}
	return out, nil
}

// Reminders returns, per task, its newest stop reminder with no later event by the orchestrator or
// the user.
func (r *AdeTaskRepo) Reminders(taskIDs []string) (map[string]model.AdeTaskEvent, error) {
	out := map[string]model.AdeTaskEvent{}
	evs, err := r.standing(taskIDs, model.AdeEventStopReminder, "")
	if err != nil {
		return nil, fmt.Errorf("repos: reminders: %w", err)
	}
	for _, e := range evs {
		out[e.TaskID] = e
	}
	return out, nil
}

// UndeliveredRequests counts, per task, the Kira requests no orchestrator session has received.
func (r *AdeTaskRepo) UndeliveredRequests(taskIDs []string) (map[string]int, error) {
	out := map[string]int{}
	if len(taskIDs) == 0 {
		return out, nil
	}
	c := kiraschema.AdeTaskEvents
	sb := r.Dialect.Select(c.TaskID, "COUNT(*)").From(c.Table)
	sb.Where(sb.In(c.TaskID, sqlb.Args(taskIDs)...), sb.Equal(c.Kind, model.AdeEventMessage), sb.Equal(c.ActorRole, model.AdeActorKira),
		c.DeliveredAt+" IS NULL", "json_extract("+c.Data+", '$.to') = 'orchestrator'", "json_extract("+c.Data+", '$.request') IS NOT NULL").GroupBy(c.TaskID)
	rows, err := sqlb.Query(r.DB, sb)
	if err != nil {
		return nil, fmt.Errorf("repos: undelivered requests: %w", err)
	}
	defer rows.Close()
	for rows.Next() {
		var id string
		var n int
		if err := rows.Scan(&id, &n); err != nil {
			return nil, fmt.Errorf("repos: undelivered requests: %w", err)
		}
		out[id] = n
	}
	return out, rows.Err()
}

// LatestWaits returns, per task, its newest waiting line by an orchestrator or the user; a task
// with none is absent. A status.set event from before waiting.set counts, its waitingOn only.
func (r *AdeTaskRepo) LatestWaits(taskIDs []string) (map[string]model.AdeWaiting, error) {
	return r.latestWaits(kiraschema.AdeTaskEvents.TaskID, taskIDs, false)
}

// LatestSessionWaits returns, per session, the newest waiting line of its step agent.
func (r *AdeTaskRepo) LatestSessionWaits(sessionIDs []string) (map[string]model.AdeWaiting, error) {
	return r.latestWaits(kiraschema.AdeTaskEvents.ActorSession, sessionIDs, true)
}

// latestWaits returns the newest waiting event per value of keyCol; stepOnly picks step actors,
// otherwise every other actor.
func (r *AdeTaskRepo) latestWaits(keyCol string, keys []string, stepOnly bool) (map[string]model.AdeWaiting, error) {
	out := map[string]model.AdeWaiting{}
	if len(keys) == 0 {
		return out, nil
	}
	sb := r.latestWaitsQuery(keyCol, keys, stepOnly)
	rows, err := sqlb.Query(r.DB, sb)
	if err != nil {
		return nil, fmt.Errorf("repos: latest waits: %w", err)
	}
	defer rows.Close()
	for rows.Next() {
		var key string
		var w model.AdeWaiting
		if err := rows.Scan(&key, &w.WaitingOn, &w.ByRole, &w.BySession, &w.ByName); err != nil {
			return nil, fmt.Errorf("repos: latest waits: %w", err)
		}
		out[key] = w
	}
	return out, rows.Err()
}

func (r *AdeTaskRepo) latestWaitsQuery(keyCol string, keys []string, stepOnly bool) *sqlbuilder.SelectBuilder {
	c := kiraschema.AdeTaskEvents
	role := func(alias string) string {
		op := " <> "
		if stepOnly {
			op = " = "
		}
		return alias + "." + c.ActorRole + op + "'" + model.AdeActorStep + "'"
	}
	// Legacy status.set events stay readable until the v0.5 minor bump.
	kinds := func(alias string) string {
		return alias + "." + c.Kind + " IN ('" + model.AdeEventWaitingSet + "', '" + model.AdeEventStatusSet + "')"
	}
	sb := r.Dialect.Select("e."+keyCol, "COALESCE(json_extract(e."+c.Data+", '$.waitingOn'), '')",
		"e."+c.ActorRole, "e."+c.ActorSession, "e."+c.ActorName).From(c.Table + " e")
	sb.Where(sb.In("e."+keyCol, sqlb.Args(keys)...), kinds("e"), role("e"),
		"e."+sqlb.RowID+" = (SELECT MAX(x."+sqlb.RowID+") FROM "+c.Table+" x WHERE x."+keyCol+" = e."+keyCol+" AND "+kinds("x")+" AND "+role("x")+")")
	return sb
}

// SandboxDenials returns, per task, the newest sandbox.denied event that no later user
// sandbox.set or sandbox.ack event clears.
func (r *AdeTaskRepo) SandboxDenials(taskIDs []string) (map[string]model.AdeTaskEvent, error) {
	out := map[string]model.AdeTaskEvent{}
	if len(taskIDs) == 0 {
		return out, nil
	}
	c := kiraschema.AdeTaskEvents
	sb := r.Dialect.Select(
		"d."+c.ID, "d."+c.TaskID, "d."+c.At, "d."+c.Kind, "d."+c.ActorRole, "d."+c.ActorSession, "d."+c.ActorName, "d."+c.Data,
		"COALESCE(d."+c.DeliveredAt+", 0)").From(c.Table + " d")
	sb.Where(sb.In("d."+c.TaskID, sqlb.Args(taskIDs)...), sb.Equal("d."+c.Kind, model.AdeEventSandboxDenied),
		"d."+sqlb.RowID+" = (SELECT MAX(x."+sqlb.RowID+") FROM "+c.Table+" x WHERE x."+c.TaskID+" = d."+c.TaskID+" AND x."+c.Kind+" = d."+c.Kind+")",
		"NOT EXISTS (SELECT 1 FROM "+c.Table+" e WHERE e."+c.TaskID+" = d."+c.TaskID+" AND e."+sqlb.RowID+" > d."+sqlb.RowID+
			" AND e."+c.ActorRole+" = '"+model.AdeActorUser+"' AND e."+c.Kind+" IN ('"+model.AdeEventSandboxSet+"', '"+model.AdeEventSandboxAck+"'))")
	rows, err := r.queryEvents(sb)
	if err != nil {
		return nil, fmt.Errorf("repos: sandbox denials: %w", err)
	}
	for _, e := range rows {
		out[e.TaskID] = e
	}
	return out, nil
}
