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
	"COALESCE(" + kiraschema.AdeTaskEvents.SentAt + ", 0)", "COALESCE(" + kiraschema.AdeTaskEvents.MailRef + ", '')",
}

func (r *AdeTaskRepo) selectEvents() *sqlbuilder.SelectBuilder {
	return r.Dialect.Select(eventCols...).From(kiraschema.AdeTaskEvents.Table)
}

func (r *AdeTaskRepo) queryEvents(b sqlb.Builder) ([]model.AdeTaskEvent, error) {
	rows, err := sqlb.Query(r.DB, b)
	return sqlitex.QueryAll(rows, err, func(rows *sql.Rows) (model.AdeTaskEvent, bool, error) {
		var e model.AdeTaskEvent
		err := rows.Scan(&e.ID, &e.TaskID, &e.At, &e.Kind, &e.ActorRole, &e.ActorSession, &e.ActorName, &e.Data, &e.DeliveredAt, &e.SentAt, &e.MailRef)
		return e, true, err
	})
}

// AppendEvent stores one timeline event. A message with DeliveredAt 0 stays undelivered.
func (r *AdeTaskRepo) AppendEvent(e model.AdeTaskEvent) error {
	return appendEvent(r.DB, r.Dialect, e)
}

func appendEvent(q sqlb.Querier, d sqlb.Dialect, e model.AdeTaskEvent) error {
	c := kiraschema.AdeTaskEvents
	var delivered any
	if e.DeliveredAt > 0 {
		delivered = e.DeliveredAt
	}
	ib := d.InsertInto(c.Table).
		Cols(c.ID, c.TaskID, c.At, c.Kind, c.ActorRole, c.ActorSession, c.ActorName, c.Data, c.DeliveredAt).
		Values(e.ID, e.TaskID, e.At, e.Kind, e.ActorRole, e.ActorSession, e.ActorName, e.Data, delivered)
	if _, err := sqlb.Exec(q, ib); err != nil {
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

// MarkSent stamps the messages as pasted at `at` under ref, "" when the paste carries none.
// Delivered rows stay as they are.
func (r *AdeTaskRepo) MarkSent(ids []string, at int64, ref string) error {
	c := kiraschema.AdeTaskEvents
	var mailRef any
	if ref != "" {
		mailRef = ref
	}
	return r.updatePending("mark sent", ids, func(ub *sqlbuilder.UpdateBuilder) []string {
		return []string{ub.Assign(c.SentAt, at), ub.Assign(c.MailRef, mailRef)}
	})
}

// MarkUnsent puts messages that never reached their recipient back in the queue.
func (r *AdeTaskRepo) MarkUnsent(ids []string) error {
	c := kiraschema.AdeTaskEvents
	return r.updatePending("mark unsent", ids, func(ub *sqlbuilder.UpdateBuilder) []string {
		return []string{ub.Assign(c.SentAt, nil), ub.Assign(c.MailRef, nil)}
	})
}

// UnsentNotices lists, across tasks, Kira's never sent messages that carry one of requests.
func (r *AdeTaskRepo) UnsentNotices(requests []string) ([]model.AdeTaskEvent, error) {
	sb := r.selectNotices(requests)
	sb.Where(kiraschema.AdeTaskEvents.SentAt + " IS NULL")
	return r.queryEvents(sb)
}

// UndeliveredNotices lists, across tasks, Kira's undelivered messages that carry one of requests,
// pasted ones included.
func (r *AdeTaskRepo) UndeliveredNotices(requests []string) ([]model.AdeTaskEvent, error) {
	return r.queryEvents(r.selectNotices(requests))
}

func (r *AdeTaskRepo) selectNotices(requests []string) *sqlbuilder.SelectBuilder {
	c := kiraschema.AdeTaskEvents
	sb := r.selectEvents()
	sb.Where(sb.Equal(c.Kind, model.AdeEventMessage), sb.Equal(c.ActorRole, model.AdeActorKira), c.DeliveredAt+" IS NULL",
		"json_extract("+c.Data+", '$.request') IN ("+sb.Var(sqlbuilder.List(sqlb.Args(requests)))+")")
	return sb
}

// Readdress moves the undelivered messages of ids to the recipient `to` and queues them again.
func (r *AdeTaskRepo) Readdress(ids []string, to string) error {
	c := kiraschema.AdeTaskEvents
	return r.updatePending("readdress", ids, func(ub *sqlbuilder.UpdateBuilder) []string {
		return []string{
			c.Data + " = json_set(" + c.Data + ", '$.to', " + ub.Var(to) + ")",
			ub.Assign(c.SentAt, nil), ub.Assign(c.MailRef, nil),
		}
	})
}

// DropUnsent deletes the messages of ids that were never pasted or delivered.
func (r *AdeTaskRepo) DropUnsent(ids []string) error {
	if len(ids) == 0 {
		return nil
	}
	c := kiraschema.AdeTaskEvents
	db := r.Dialect.DeleteFrom(c.Table)
	db.Where(db.In(c.ID, sqlb.Args(ids)...), c.DeliveredAt+" IS NULL", c.SentAt+" IS NULL")
	if _, err := sqlb.Exec(r.DB, db); err != nil {
		return fmt.Errorf("repos: drop unsent: %w", err)
	}
	return nil
}

// updatePending applies set to the undelivered messages of ids.
func (r *AdeTaskRepo) updatePending(what string, ids []string, set func(*sqlbuilder.UpdateBuilder) []string) error {
	if len(ids) == 0 {
		return nil
	}
	c := kiraschema.AdeTaskEvents
	ub := r.Dialect.Update(c.Table)
	ub.Set(set(ub)...).Where(ub.In(c.ID, sqlb.Args(ids)...), c.DeliveredAt+" IS NULL")
	if _, err := sqlb.Exec(r.DB, ub); err != nil {
		return fmt.Errorf("repos: %s: %w", what, err)
	}
	return nil
}

// DeliverRefs stamps the task's undelivered messages whose paste carried one of refs and returns
// their ids.
func (r *AdeTaskRepo) DeliverRefs(taskID string, refs []string, at int64) ([]string, error) {
	if len(refs) == 0 {
		return nil, nil
	}
	c := kiraschema.AdeTaskEvents
	ub := r.Dialect.Update(c.Table)
	ub.Set(ub.Assign(c.DeliveredAt, at)).Where(ub.Equal(c.TaskID, taskID), ub.In(c.MailRef, sqlb.Args(refs)...), c.DeliveredAt+" IS NULL").Returning(c.ID)
	rows, err := sqlb.Query(r.DB, ub)
	ids, err := sqlitex.QueryAll(rows, err, func(rows *sql.Rows) (string, bool, error) {
		var id string
		err := rows.Scan(&id)
		return id, true, err
	})
	if err != nil {
		return nil, fmt.Errorf("repos: deliver refs: %w", err)
	}
	return ids, nil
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

// LatestStatuses returns, per task, the text of its newest status.set by an orchestrator or the
// user; a task with none is absent.
func (r *AdeTaskRepo) LatestStatuses(taskIDs []string) (map[string]string, error) {
	out := map[string]string{}
	if len(taskIDs) == 0 {
		return out, nil
	}
	rows, err := sqlb.Query(r.DB, r.latestStatusesQuery(taskIDs))
	if err != nil {
		return nil, fmt.Errorf("repos: latest statuses: %w", err)
	}
	defer rows.Close()
	for rows.Next() {
		var taskID, text string
		if err := rows.Scan(&taskID, &text); err != nil {
			return nil, fmt.Errorf("repos: latest statuses: %w", err)
		}
		out[taskID] = text
	}
	return out, rows.Err()
}

func (r *AdeTaskRepo) latestStatusesQuery(taskIDs []string) *sqlbuilder.SelectBuilder {
	c := kiraschema.AdeTaskEvents
	// A step agent's old line is no task status. Drop the role condition at v0.5.
	statusOf := func(alias string) string {
		return alias + "." + c.Kind + " = '" + model.AdeEventStatusSet + "' AND " + alias + "." + c.ActorRole + " <> '" + model.AdeActorStep + "'"
	}
	sb := r.Dialect.Select("e."+c.TaskID, "COALESCE(json_extract(e."+c.Data+", '$.text'), '')").From(c.Table + " e")
	sb.Where(sb.In("e."+c.TaskID, sqlb.Args(taskIDs)...), statusOf("e"),
		"e."+sqlb.RowID+" = (SELECT MAX(x."+sqlb.RowID+") FROM "+c.Table+" x WHERE x."+c.TaskID+" = e."+c.TaskID+" AND "+statusOf("x")+")")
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
		"COALESCE(d."+c.DeliveredAt+", 0)", "COALESCE(d."+c.SentAt+", 0)", "COALESCE(d."+c.MailRef+", '')").From(c.Table + " d")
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
