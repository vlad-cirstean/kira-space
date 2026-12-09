package gitreview

import (
	"bytes"
	"compress/flate"
	"context"
	"database/sql"
	"fmt"
	"io"
	"strings"
	"time"

	"github.com/kirathecat/kira-studio/internal/ids"
)

// Comment is one review_comment row; ranges are in AnchorSHA's coordinates and never rewritten:
// projection happens on read, in gitsession.
type Comment struct {
	ID            string
	Path          string
	Range         LineRange
	Body          string
	AnchorSHA     string
	AnchorBlobOID string
	CreatedAt     time.Time
	Kind          string // CommentKindChange | CommentKindQuestion
	State         string // CommentStateOpen | CommentStateAddressed
	Reply         string
	RepliedAt     *time.Time
	SentAt        *time.Time
	Origin        string // OriginCommit | OriginWorking; "" reads as commit
	AnchorContent []byte
}

const (
	CommentKindChange     = "change"
	CommentKindQuestion   = "question"
	CommentStateOpen      = "open"
	CommentStateAddressed = "addressed"
)

const MaxCommentBytes = 8 << 10

// NewCommentID mints a UUIDv7 comment id, never reused, so a client may hold one across a remove.
var NewCommentID = ids.NewID

func (s *Store) AddComment(ctx context.Context, repoID, branch string, c Comment) (Comment, error) {
	db, err := s.conn()
	if err != nil {
		return Comment{}, err
	}

	tx, err := db.BeginTx(ctx, nil)
	if err != nil {
		return Comment{}, fmt.Errorf("gitreview: begin AddComment: %w", err)
	}
	defer func() { _ = tx.Rollback() }() // no-op once Commit has succeeded

	sessionID, err := upsertSession(ctx, tx, repoID, branch, time.Now().UnixMilli())
	if err != nil {
		return Comment{}, err
	}

	if c.Kind == "" {
		c.Kind = CommentKindChange
	}
	if c.Origin == "" {
		c.Origin = OriginCommit
	}
	var anchorContent []byte
	if c.Origin == OriginWorking && len(c.AnchorContent) > 0 {
		if anchorContent, err = Compress(c.AnchorContent); err != nil {
			return Comment{}, err
		}
	}
	c.State = CommentStateOpen
	id := NewCommentID()
	_, err = tx.ExecContext(ctx, `
		INSERT INTO review_comment
			(id, session_id, path, start_line, end_line, body, anchor_sha, anchor_blob_oid, created_at, kind, origin, anchor_content)
		VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
	`, id, sessionID, c.Path, c.Range.Start, c.Range.End, c.Body, c.AnchorSHA, c.AnchorBlobOID,
		c.CreatedAt.UnixMilli(), c.Kind, c.Origin, anchorContent)
	if err != nil {
		return Comment{}, fmt.Errorf("gitreview: insert review_comment: %w", err)
	}

	if err := tx.Commit(); err != nil {
		return Comment{}, fmt.Errorf("gitreview: commit AddComment: %w", err)
	}
	c.ID = id
	s.changed(repoID, branch)
	return c, nil
}

// Comments returns every comment for (repoID, branch) in stored-coordinate order; SortAnchored
// applies the authoritative order after projection. nil when no session exists.
func (s *Store) Comments(ctx context.Context, repoID, branch string) ([]Comment, error) {
	db, id, ok, err := s.session(ctx, repoID, branch)
	if err != nil {
		return nil, err
	}
	if !ok {
		return nil, nil
	}

	return queryComments(ctx, db, id, false)
}

func (s *Store) OpenComments(ctx context.Context, repoID, branch string) ([]Comment, error) {
	db, id, ok, err := s.session(ctx, repoID, branch)
	if err != nil {
		return nil, err
	}
	if !ok {
		return nil, nil
	}
	return queryComments(ctx, db, id, true)
}

func queryComments(ctx context.Context, db *sql.DB, sessionID int64, openOnly bool) ([]Comment, error) {
	q := `
		SELECT id, path, start_line, end_line, body, anchor_sha, anchor_blob_oid, created_at,
			kind, state, reply, replied_at, sent_at, origin, anchor_content
		FROM review_comment WHERE session_id = ?`
	if openOnly {
		q += ` AND state = 'open'`
	}
	rows, err := db.QueryContext(ctx, q+` ORDER BY path, start_line, end_line, created_at, id`, sessionID)
	if err != nil {
		return nil, fmt.Errorf("gitreview: query review_comment: %w", err)
	}
	defer rows.Close()

	var out []Comment
	for rows.Next() {
		var c Comment
		var createdAtMillis int64
		var repliedAt, sentAt sql.NullInt64
		var anchorContent []byte
		if err := rows.Scan(&c.ID, &c.Path, &c.Range.Start, &c.Range.End, &c.Body,
			&c.AnchorSHA, &c.AnchorBlobOID, &createdAtMillis,
			&c.Kind, &c.State, &c.Reply, &repliedAt, &sentAt, &c.Origin, &anchorContent); err != nil {
			return nil, fmt.Errorf("gitreview: scan review_comment: %w", err)
		}
		c.CreatedAt = time.UnixMilli(createdAtMillis)
		if len(anchorContent) > 0 {
			if c.AnchorContent, err = decompressAnchor(anchorContent); err != nil {
				return nil, err
			}
		}
		if repliedAt.Valid {
			t := time.UnixMilli(repliedAt.Int64)
			c.RepliedAt = &t
		}
		if sentAt.Valid {
			t := time.UnixMilli(sentAt.Int64)
			c.SentAt = &t
		}
		out = append(out, c)
	}
	if err := rows.Err(); err != nil {
		return nil, fmt.Errorf("gitreview: iterate review_comment: %w", err)
	}
	return out, nil
}

// SetCommentState reopens or addresses one comment; false when the id matches nothing in this
// session.
func (s *Store) SetCommentState(ctx context.Context, repoID, branch string, id, state string) (bool, error) {
	return s.updateComment(ctx, repoID, branch, `state = ?`, []any{state}, id)
}

// EditComment replaces body and kind; range, anchor, state and reply stay, and sent_at clears.
func (s *Store) EditComment(ctx context.Context, repoID, branch string, id, body, kind string) (bool, error) {
	return s.updateComment(ctx, repoID, branch, `body = ?, kind = ?, sent_at = NULL`, []any{body, kind}, id)
}

func (s *Store) ReplyComment(ctx context.Context, repoID, branch string, id, reply string, resolved bool, at time.Time) (bool, error) {
	state := CommentStateOpen
	if resolved {
		state = CommentStateAddressed
	}
	return s.updateComment(ctx, repoID, branch, `reply = ?, replied_at = ?, state = ?`,
		[]any{reply, at.UnixMilli(), state}, id)
}

// AgentReply stores an agent's reply; the state changes only while the comment is still as sent. An
// edit clears sent_at, so a reply to the old text never resolves the new one.
func (s *Store) AgentReply(ctx context.Context, repoID, branch string, id, reply string, resolved bool, at time.Time) (bool, error) {
	state := CommentStateOpen
	if resolved {
		state = CommentStateAddressed
	}
	return s.updateComment(ctx, repoID, branch,
		`reply = ?, replied_at = ?, state = CASE WHEN sent_at IS NULL THEN state ELSE ? END`,
		[]any{reply, at.UnixMilli(), state}, id)
}

// SentComment names a comment and the body that went out; MarkSent stamps it only while the body
// still matches.
type SentComment struct {
	ID   string
	Body string
}

func (s *Store) MarkSent(ctx context.Context, repoID, branch string, sent []SentComment, at time.Time) error {
	if len(sent) == 0 {
		return nil
	}
	db, err := s.conn()
	if err != nil {
		return err
	}
	tx, err := db.BeginTx(ctx, nil)
	if err != nil {
		return fmt.Errorf("gitreview: begin MarkSent: %w", err)
	}
	defer func() { _ = tx.Rollback() }()
	for _, c := range sent {
		if _, err := tx.ExecContext(ctx, `UPDATE review_comment SET sent_at = ? WHERE id = ? AND body = ? AND session_id = (
			SELECT id FROM review_session WHERE repo_id = ? AND branch = ?
		)`, at.UnixMilli(), c.ID, c.Body, repoID, branch); err != nil {
			return fmt.Errorf("gitreview: mark sent: %w", err)
		}
	}
	if err := tx.Commit(); err != nil {
		return fmt.Errorf("gitreview: commit MarkSent: %w", err)
	}
	s.changed(repoID, branch)
	return nil
}

func (s *Store) updateComment(ctx context.Context, repoID, branch, set string, args []any, id string) (bool, error) {
	return s.updateComments(ctx, repoID, branch, set, args, []string{id})
}

func (s *Store) updateComments(ctx context.Context, repoID, branch, set string, args []any, ids []string) (bool, error) {
	db, err := s.conn()
	if err != nil {
		return false, err
	}
	marks := strings.TrimSuffix(strings.Repeat("?,", len(ids)), ",")
	args = append([]any{}, args...)
	for _, id := range ids {
		args = append(args, id)
	}
	args = append(args, repoID, branch)
	res, err := db.ExecContext(ctx, `UPDATE review_comment SET `+set+` WHERE id IN (`+marks+`) AND session_id = (
		SELECT id FROM review_session WHERE repo_id = ? AND branch = ?
	)`, args...)
	if err != nil {
		return false, fmt.Errorf("gitreview: update review_comment: %w", err)
	}
	n, err := res.RowsAffected()
	if err != nil {
		return false, fmt.Errorf("gitreview: read RowsAffected: %w", err)
	}
	if n > 0 {
		s.changed(repoID, branch)
	}
	return n > 0, nil
}

// RemoveComment deletes one comment scoped to the session, so another session's id matches nothing;
// false when already gone.
func (s *Store) RemoveComment(ctx context.Context, repoID, branch string, id string) (bool, error) {
	db, err := s.conn()
	if err != nil {
		return false, err
	}
	res, err := db.ExecContext(ctx, `
		DELETE FROM review_comment WHERE id = ? AND session_id = (
			SELECT id FROM review_session WHERE repo_id = ? AND branch = ?
		)
	`, id, repoID, branch)
	if err != nil {
		return false, fmt.Errorf("gitreview: delete review_comment: %w", err)
	}
	n, err := res.RowsAffected()
	if err != nil {
		return false, fmt.Errorf("gitreview: read RowsAffected: %w", err)
	}
	if n > 0 {
		s.changed(repoID, branch)
	}
	return n > 0, nil
}

// RemoveComments deletes the given comments of this session with one statement and returns the
// count.
func (s *Store) RemoveComments(ctx context.Context, repoID, branch string, ids []string) (int, error) {
	if len(ids) == 0 {
		return 0, nil
	}
	db, err := s.conn()
	if err != nil {
		return 0, err
	}
	marks := strings.TrimSuffix(strings.Repeat("?,", len(ids)), ",")
	args := make([]any, 0, len(ids)+2)
	for _, id := range ids {
		args = append(args, id)
	}
	args = append(args, repoID, branch)
	res, err := db.ExecContext(ctx, `DELETE FROM review_comment WHERE id IN (`+marks+`) AND session_id = (
		SELECT id FROM review_session WHERE repo_id = ? AND branch = ?
	)`, args...)
	if err != nil {
		return 0, fmt.Errorf("gitreview: delete review_comments: %w", err)
	}
	n, err := res.RowsAffected()
	if err != nil {
		return 0, fmt.Errorf("gitreview: read RowsAffected: %w", err)
	}
	if n > 0 {
		s.changed(repoID, branch)
	}
	return int(n), nil
}

// ClearComments removes every comment for one session and nothing else, running no
// incremental_vacuum; returns the count.
func (s *Store) ClearComments(ctx context.Context, repoID, branch string) (int, error) {
	db, err := s.conn()
	if err != nil {
		return 0, err
	}
	res, err := db.ExecContext(ctx, `
		DELETE FROM review_comment WHERE session_id = (
			SELECT id FROM review_session WHERE repo_id = ? AND branch = ?
		)
	`, repoID, branch)
	if err != nil {
		return 0, fmt.Errorf("gitreview: clear review_comment: %w", err)
	}
	n, err := res.RowsAffected()
	if err != nil {
		return 0, fmt.Errorf("gitreview: read RowsAffected: %w", err)
	}
	if n > 0 {
		s.changed(repoID, branch)
	}
	return int(n), nil
}

// decompressAnchor inflates a stored anchor_content BLOB; the decoder is capped one byte past
// MaxSnapshotBytes.
func decompressAnchor(compressed []byte) ([]byte, error) {
	r := flate.NewReader(bytes.NewReader(compressed))
	defer r.Close()
	raw, err := io.ReadAll(io.LimitReader(r, MaxSnapshotBytes+1))
	if err != nil {
		return nil, fmt.Errorf("gitreview: flate decode anchor_content: %w", err)
	}
	if len(raw) > MaxSnapshotBytes {
		return nil, fmt.Errorf("gitreview: anchor_content exceeds %d bytes", MaxSnapshotBytes)
	}
	return raw, nil
}
