package repos

import (
	"crypto/sha256"
	"database/sql"
	"encoding/binary"
	"encoding/hex"
	"errors"
	"fmt"

	"github.com/kirathecat/kira-studio/internal/kiraschema"
	"github.com/kirathecat/kira-studio/internal/sqlb"
)

// ProofCache is the SQLite cache of proof folders, written in the proof unit's file transaction.
type ProofCache struct{ Dialect sqlb.Dialect }

// ProofUnit is a proof session with its task link.
type ProofUnit struct {
	Session ProofSessionRow
	TaskID  string
	Slug    string
	// LinkSource and LinkSession name the writer: agent or user, plus session key.
	LinkSource, LinkSession string
}

// ByTaskSlug returns the proof of a task folder; nil when none.
func (c ProofCache) ByTaskSlug(q sqlb.Querier, taskID, slug string) (*ProofUnit, error) {
	ps, tl := kiraschema.ProofSessions, kiraschema.ProofTaskLinks
	cols := append(proofAlias("s", proofSessionCols...), "l."+tl.Source, "l."+tl.KiraSessionID)
	sb := c.Dialect.Select(cols...).From(tl.Table + " l")
	sb.Join(ps.Table+" s", "s."+ps.ID+" = l."+tl.SessionID)
	sb.Where(sb.Equal("l."+tl.TaskID, taskID), sb.Equal("l."+tl.Slug, slug))
	u := &ProofUnit{TaskID: taskID, Slug: slug}
	var err error
	u.Session, err = scanProofSession(withExtra{sqlb.QueryRow(q, sb), []any{&u.LinkSource, &u.LinkSession}})
	if errors.Is(err, sql.ErrNoRows) {
		return nil, nil
	}
	if err != nil {
		return nil, err
	}
	return u, nil
}

// withExtra scans trailing columns after the ones the wrapped scanner reads.
type withExtra struct {
	rowScanner
	extra []any
}

func (w withExtra) Scan(dest ...any) error { return w.rowScanner.Scan(append(dest, w.extra...)...) }

// SlugsOfTask lists the slugs of a task's proofs.
func (c ProofCache) SlugsOfTask(q sqlb.Querier, taskID string) ([]string, error) {
	tl := kiraschema.ProofTaskLinks
	sb := c.Dialect.Select(tl.Slug).From(tl.Table)
	sb.Where(sb.Equal(tl.TaskID, taskID), sb.NotEqual(tl.Slug, "")).OrderBy(tl.Slug)
	rows, err := sqlb.Query(q, sb)
	return queryAll(rows, err, func(rows *sql.Rows) (string, error) {
		var s string
		return s, rows.Scan(&s)
	})
}

// LatestSlug is the folder slug of the task's newest proof, "" when it has none.
func (c ProofCache) LatestSlug(q sqlb.Querier, taskID string) (string, error) {
	ps, tl := kiraschema.ProofSessions, kiraschema.ProofTaskLinks
	sb := c.Dialect.Select("l." + tl.Slug).From(tl.Table + " l")
	sb.Join(ps.Table+" s", "s."+ps.ID+" = l."+tl.SessionID)
	sb.Where(sb.Equal("l."+tl.TaskID, taskID), sb.NotEqual("l."+tl.Slug, "")).OrderBy("s."+ps.CreatedAt+" DESC", "s."+ps.ID+" DESC").Limit(1)
	var slug string
	err := sqlb.QueryRow(q, sb).Scan(&slug)
	if errors.Is(err, sql.ErrNoRows) {
		return "", nil
	}
	return slug, err
}

// Steps lists a revision's steps with payload, in ordinal order.
func (c ProofCache) Steps(q sqlb.Querier, sessionID string, rev int) ([]ProofStepRow, error) {
	st := kiraschema.ProofSteps
	sb := c.Dialect.Select(st.Ordinal, st.StepKey, st.Description, st.Query, st.Language, st.Source, st.View, st.Payload).From(st.Table)
	sb.Where(sb.Equal(st.SessionID, sessionID), sb.Equal(st.Rev, rev)).OrderBy(st.Ordinal)
	rows, err := sqlb.Query(q, sb)
	return queryAll(rows, err, func(rows *sql.Rows) (ProofStepRow, error) {
		s := ProofStepRow{SessionID: sessionID, Rev: rev}
		err := rows.Scan(&s.Ordinal, &s.StepKey, &s.Description, &s.Query, &s.Language, &s.Source, &s.View, &s.Payload)
		s.PayloadBytes = len(s.Payload)
		return s, err
	})
}

// NameTakenBy returns the id of the proof in a task holding the name, "" when free.
func (c ProofCache) NameTakenBy(q sqlb.Querier, taskID, name string) (string, error) {
	ps := kiraschema.ProofSessions
	sb := c.Dialect.Select(ps.ID).From(ps.Table)
	sb.Where(sb.Equal(ps.NameKey, ProofNameKey(taskID, name)))
	var id string
	err := sqlb.QueryRow(q, sb).Scan(&id)
	if errors.Is(err, sql.ErrNoRows) {
		return "", nil
	}
	return id, err
}

// ProofNew is a new proof: session, link and first revision in one write.
type ProofNew struct {
	ID, TaskID, Slug, Name, Summary string
	// By is the writing session key, "" for a user; Source is agent or user.
	By, Source string
	Steps      []ProofStepRow
	Now        int64
}

// Create writes a new closed proof with revision 1 as its current one.
func (c ProofCache) Create(q sqlb.Querier, p ProofNew) error {
	ps, pr, tl := kiraschema.ProofSessions, kiraschema.ProofRevisions, kiraschema.ProofTaskLinks
	ins := c.Dialect.InsertInto(ps.Table).Cols(ps.ID, ps.Name, ps.NameKey, ps.State, ps.CurrentRev, ps.Summary, ps.CreatedAt, ps.ClosedAt, ps.UpdatedAt).
		Values(p.ID, p.Name, ProofNameKey(p.TaskID, p.Name), "closed", 1, p.Summary, p.Now, p.Now, p.Now)
	if _, err := sqlb.Exec(q, ins); err != nil {
		return fmt.Errorf("repos/proof: create: %w", err)
	}
	rev := c.Dialect.InsertInto(pr.Table).Cols(pr.SessionID, pr.Rev, pr.State, pr.CreatedAt, pr.ClosedAt).Values(p.ID, 1, "current", p.Now, p.Now)
	if _, err := sqlb.Exec(q, rev); err != nil {
		return fmt.Errorf("repos/proof: create revision: %w", err)
	}
	if err := c.insertSteps(q, p.ID, 1, p.Steps, nil); err != nil {
		return err
	}
	lk := c.Dialect.InsertInto(tl.Table).Cols(tl.SessionID, tl.TaskID, tl.Source, tl.KiraSessionID, tl.LinkedAt, tl.Slug).Values(p.ID, p.TaskID, p.Source, p.By, p.Now, p.Slug)
	if _, err := sqlb.Exec(q, lk); err != nil {
		return fmt.Errorf("repos/proof: link: %w", err)
	}
	return nil
}

// ProofEdit proposes a new revision of an existing proof.
type ProofEdit struct {
	SessionID, Name, Summary string
	Steps                    []ProofStepRow
	// Origin maps a new step's index to its ancestor step's ordinal; nil when added.
	Origin map[int]int
	Now    int64
}

// Propose stores a pending revision, replacing any earlier one; AcceptEdit copies name and summary.
func (c ProofCache) Propose(q sqlb.Querier, e ProofEdit) error {
	if err := c.DropPending(q, e.SessionID, e.Now); err != nil {
		return err
	}
	ps, pr := kiraschema.ProofSessions, kiraschema.ProofRevisions
	var cur int
	sel := c.Dialect.Select(ps.CurrentRev).From(ps.Table)
	sel.Where(sel.Equal(ps.ID, e.SessionID))
	if err := sqlb.QueryRow(q, sel).Scan(&cur); err != nil {
		return fmt.Errorf("repos/proof: propose: %w", err)
	}
	rev := cur + 1
	ins := c.Dialect.InsertInto(pr.Table).Cols(pr.SessionID, pr.Rev, pr.State, pr.CreatedAt, pr.ClosedAt, pr.Name, pr.Summary, pr.Reason).
		Values(e.SessionID, rev, "pending", e.Now, e.Now, e.Name, e.Summary, "")
	if _, err := sqlb.Exec(q, ins); err != nil {
		return fmt.Errorf("repos/proof: propose revision: %w", err)
	}
	if err := c.insertSteps(q, e.SessionID, rev, e.Steps, e.Origin); err != nil {
		return err
	}
	up := c.Dialect.Update(ps.Table)
	up.Set(up.Assign(ps.PendingRev, rev), up.Assign(ps.UpdatedAt, e.Now)).Where(up.Equal(ps.ID, e.SessionID))
	_, err := sqlb.Exec(q, up)
	return err
}

// DropPending deletes the pending revision, if any.
func (c ProofCache) DropPending(q sqlb.Querier, sessionID string, now int64) error {
	ps, pr := kiraschema.ProofSessions, kiraschema.ProofRevisions
	var pend sql.NullInt64
	sel := c.Dialect.Select(ps.PendingRev).From(ps.Table)
	sel.Where(sel.Equal(ps.ID, sessionID))
	if err := sqlb.QueryRow(q, sel).Scan(&pend); err != nil {
		return err
	}
	if !pend.Valid {
		return nil
	}
	del := c.Dialect.DeleteFrom(pr.Table)
	del.Where(del.Equal(pr.SessionID, sessionID), del.Equal(pr.Rev, pend.Int64))
	if _, err := sqlb.Exec(q, del); err != nil {
		return err
	}
	up := c.Dialect.Update(ps.Table)
	up.Set(ps.PendingRev+" = NULL", up.Assign(ps.UpdatedAt, now)).Where(up.Equal(ps.ID, sessionID))
	_, err := sqlb.Exec(q, up)
	return err
}

// Delete removes a proof with everything under it.
func (c ProofCache) Delete(q sqlb.Querier, sessionID string) error {
	ps := kiraschema.ProofSessions
	del := c.Dialect.DeleteFrom(ps.Table)
	del.Where(del.Equal(ps.ID, sessionID))
	_, err := sqlb.Exec(q, del)
	return err
}

func (c ProofCache) insertSteps(q sqlb.Querier, id string, rev int, steps []ProofStepRow, origin map[int]int) error {
	st := kiraschema.ProofSteps
	for i, s := range steps {
		diff := s.Diff
		if diff == "" {
			diff = "added"
		}
		ins := c.Dialect.InsertInto(st.Table).
			Cols(st.SessionID, st.Rev, st.Ordinal, st.StepKey, st.Description, st.Query, st.Language, st.Source, st.View, st.Payload, st.PayloadBytes, st.Diff, st.OriginOrdinal).
			Values(id, rev, i+1, s.StepKey, s.Description, s.Query, s.Language, s.Source, s.View, s.Payload, len(s.Payload), diff, originOf(origin, i))
		if _, err := sqlb.Exec(q, ins); err != nil {
			return fmt.Errorf("repos/proof: step %d: %w", i+1, err)
		}
	}
	return nil
}

func originOf(m map[int]int, i int) any {
	if o, ok := m[i]; ok {
		return o
	}
	return nil
}

// LinkOf returns the task and proof folder of a session; ok is false when it has no folder.
func (r *ProofRepo) LinkOf(sessionID string) (taskID, slug string, ok bool, err error) {
	tl := kiraschema.ProofTaskLinks
	sb := r.Dialect.Select(tl.TaskID, tl.Slug).From(tl.Table)
	sb.Where(sb.Equal(tl.SessionID, sessionID))
	err = sqlb.QueryRow(r.DB, sb).Scan(&taskID, &slug)
	if errors.Is(err, sql.ErrNoRows) {
		return "", "", false, nil
	}
	return taskID, slug, err == nil && slug != "", err
}

// SlugOf returns the folder slug of a proof session, "" when unknown.
func (c ProofCache) SlugOf(q sqlb.Querier, sessionID string) (string, error) {
	tl := kiraschema.ProofTaskLinks
	sb := c.Dialect.Select(tl.Slug).From(tl.Table)
	sb.Where(sb.Equal(tl.SessionID, sessionID))
	var slug string
	err := sqlb.QueryRow(q, sb).Scan(&slug)
	if errors.Is(err, sql.ErrNoRows) {
		return "", nil
	}
	return slug, err
}

// ByTaskSlug reads the proof of a task folder outside any transaction; nil when none.
func (r *ProofRepo) ByTaskSlug(taskID, slug string) (*ProofUnit, error) {
	return ProofCache{r.Dialect}.ByTaskSlug(r.DB, taskID, slug)
}

// LegacyProof is a closed session attached to a task before proofs moved to files.
type LegacyProof struct {
	Session  ProofSessionRow
	LinkedAt int64
	// Cur and Pend are the current and pending revision steps; Pend is nil without one.
	Cur, Pend  []ProofStepRow
	PendReason string
}

// LegacyProofs lists a task's sessions whose link has no folder yet, oldest first.
func (r *ProofRepo) LegacyProofs(taskID string) ([]LegacyProof, error) {
	ps, tl := kiraschema.ProofSessions, kiraschema.ProofTaskLinks
	sb := r.Dialect.Select(append(proofAlias("s", proofSessionCols...), "l."+tl.LinkedAt)...).From(tl.Table + " l")
	sb.Join(ps.Table+" s", "s."+ps.ID+" = l."+tl.SessionID)
	sb.Where(sb.Equal("l."+tl.TaskID, taskID), sb.Equal("l."+tl.Slug, ""), sb.Equal("s."+ps.State, "closed")).
		OrderBy("s."+ps.CreatedAt, "s."+ps.ID)
	rows, err := sqlb.Query(r.DB, sb)
	list, err := queryAll(rows, err, func(rows *sql.Rows) (LegacyProof, error) {
		var p LegacyProof
		var cur, pend, closed sql.NullInt64
		s := &p.Session
		err := rows.Scan(&s.ID, &s.Name, &s.NameKey, &s.State, &cur, &pend, &s.Summary, &s.CreatedAt, &closed, &s.UpdatedAt, &p.LinkedAt)
		s.CurrentRev, s.PendingRev, s.ClosedAt = nullInt(cur), nullInt(pend), nullInt64(closed)
		return p, err
	})
	if err != nil {
		return nil, err
	}
	c := ProofCache{r.Dialect}
	pr := kiraschema.ProofRevisions
	for i := range list {
		s := list[i].Session
		if s.CurrentRev == nil {
			continue
		}
		if list[i].Cur, err = c.Steps(r.DB, s.ID, *s.CurrentRev); err != nil {
			return nil, err
		}
		if s.PendingRev == nil {
			continue
		}
		if list[i].Pend, err = c.Steps(r.DB, s.ID, *s.PendingRev); err != nil {
			return nil, err
		}
		q := r.Dialect.Select(pr.Reason).From(pr.Table)
		q.Where(q.Equal(pr.SessionID, s.ID), q.Equal(pr.Rev, *s.PendingRev))
		if err := sqlb.QueryRow(r.DB, q).Scan(&list[i].PendReason); err != nil && !errors.Is(err, sql.ErrNoRows) {
			return nil, err
		}
	}
	return list, nil
}

// TasklessSessions lists the sessions no task holds.
func (r *ProofRepo) TasklessSessions() ([]ProofSessionRow, error) {
	ps, tl := kiraschema.ProofSessions, kiraschema.ProofTaskLinks
	sb := r.Dialect.Select(proofAlias("s", proofSessionCols...)...).From(ps.Table + " s")
	sb.Where("NOT EXISTS (SELECT 1 FROM " + tl.Table + " l WHERE l." + tl.SessionID + " = s." + ps.ID + ")").OrderBy("s." + ps.ID)
	rows, err := sqlb.Query(r.DB, sb)
	return queryAll(rows, err, func(rows *sql.Rows) (ProofSessionRow, error) { return scanProofSession(rows) })
}

// DeleteSession removes a session with everything under it.
func (r *ProofRepo) DeleteSession(id string) error { return ProofCache{r.Dialect}.Delete(r.DB, id) }

// SetSlug gives a legacy link its proof folder.
func (c ProofCache) SetSlug(q sqlb.Querier, sessionID, slug string) error {
	tl := kiraschema.ProofTaskLinks
	up := c.Dialect.Update(tl.Table)
	up.Set(up.Assign(tl.Slug, slug)).Where(up.Equal(tl.SessionID, sessionID))
	_, err := sqlb.Exec(q, up)
	return err
}

// SetStep sets the id and payload of one step; the payload of an image step becomes its metadata.
func (c ProofCache) SetStep(q sqlb.Querier, sessionID string, rev, ordinal int, key string, payload []byte) error {
	st := kiraschema.ProofSteps
	up := c.Dialect.Update(st.Table)
	up.Set(up.Assign(st.StepKey, key), up.Assign(st.Payload, payload), up.Assign(st.PayloadBytes, len(payload))).
		Where(up.Equal(st.SessionID, sessionID), up.Equal(st.Rev, rev), up.Equal(st.Ordinal, ordinal))
	_, err := sqlb.Exec(q, up)
	return err
}

// SetRevisionText sets the name and summary a revision proposes.
func (c ProofCache) SetRevisionText(q sqlb.Querier, sessionID string, rev int, name, summary string) error {
	pr := kiraschema.ProofRevisions
	up := c.Dialect.Update(pr.Table)
	up.Set(up.Assign(pr.Name, name), up.Assign(pr.Summary, summary)).Where(up.Equal(pr.SessionID, sessionID), up.Equal(pr.Rev, rev))
	_, err := sqlb.Exec(q, up)
	return err
}

// PendingToken fingerprints the pending edit's content (name, summary, steps and their payload
// bytes), so an answer can name the edit it was shown. Empty when no edit is pending.
func (r *ProofRepo) PendingToken(id string) (string, error) {
	var pend sql.NullInt64
	ps := kiraschema.ProofSessions
	sel := r.Dialect.Select(ps.PendingRev).From(ps.Table)
	sel.Where(sel.Equal(ps.ID, id))
	if err := sqlb.QueryRow(r.DB, sel).Scan(&pend); err != nil {
		if errors.Is(err, sql.ErrNoRows) {
			return "", nil
		}
		return "", err
	}
	if !pend.Valid {
		return "", nil
	}
	return ProofCache{r.Dialect}.pendingToken(r.DB, id, int(pend.Int64))
}

func (c ProofCache) pendingToken(q sqlb.Querier, id string, rev int) (string, error) {
	h := sha256.New()
	put := func(v ...string) {
		var n [8]byte
		for _, x := range v {
			binary.BigEndian.PutUint64(n[:], uint64(len(x)))
			h.Write(n[:])
			h.Write([]byte(x))
		}
	}
	pr, st := kiraschema.ProofRevisions, kiraschema.ProofSteps
	var name, summary, reason string
	rq := c.Dialect.Select(pr.Name, pr.Summary, pr.Reason).From(pr.Table)
	rq.Where(rq.Equal(pr.SessionID, id), rq.Equal(pr.Rev, rev))
	if err := sqlb.QueryRow(q, rq).Scan(&name, &summary, &reason); err != nil {
		return "", err
	}
	put(fmt.Sprint(rev), name, summary, reason)
	sq := c.Dialect.Select(st.Ordinal, st.StepKey, st.Description, st.Query, st.Language, st.Source, st.View, st.Diff, st.Payload).From(st.Table)
	sq.Where(sq.Equal(st.SessionID, id), sq.Equal(st.Rev, rev)).OrderBy(st.Ordinal)
	rows, err := sqlb.Query(q, sq)
	if err != nil {
		return "", err
	}
	defer rows.Close()
	for rows.Next() {
		var ord int
		var key, desc, query, lang, src, view, diff string
		var payload []byte
		if err := rows.Scan(&ord, &key, &desc, &query, &lang, &src, &view, &diff, &payload); err != nil {
			return "", err
		}
		put(fmt.Sprint(ord), key, desc, query, lang, src, view, diff, string(payload))
	}
	if err := rows.Err(); err != nil {
		return "", err
	}
	return hex.EncodeToString(h.Sum(nil)[:16]), nil
}
