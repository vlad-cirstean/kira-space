package gitreview

import (
	"bytes"
	"compress/flate"
	"context"
	"database/sql"
	"errors"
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
	Kind          string  // CommentKindChange | CommentKindQuestion
	State         string  // CommentStateOpen | CommentStateAddressed
	Replies       []Reply // oldest first
	SentAt        *time.Time
	Origin        string // OriginCommit | OriginWorking; "" reads as commit
	AnchorContent []byte
}

// Reply is one review_comment_reply row.
type Reply struct {
	ID     string
	Author string // AuthorAgent | AuthorUser
	Body   string
	At     time.Time
}

const (
	AuthorAgent = "agent"
	AuthorUser  = "user"
)

// ErrCommentNotFound means no stored comment has the id.
var ErrCommentNotFound = errors.New("gitreview: no such comment")

const (
	CommentKindChange     = "change"
	CommentKindQuestion   = "question"
	CommentStateOpen      = "open"
	CommentStateAddressed = "addressed"
)

const MaxCommentBytes = 8 << 10

// NormalizeBody normalises \r\n and \r to \n, then trims; a comment or reply body empty after it is
// refused.
func NormalizeBody(raw string) string {
	normalized := strings.ReplaceAll(raw, "\r\n", "\n")
	normalized = strings.ReplaceAll(normalized, "\r", "\n")
	return strings.TrimSpace(normalized)
}

// NewCommentID mints a UUIDv7 comment id, never reused, so a client may hold one across a remove.
var NewCommentID = ids.NewID

// NewReplyID mints a UUIDv7 reply id.
var NewReplyID = ids.NewID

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
	c.State = CommentStateOpen
	c.ID = NewCommentID()
	c.SentAt, c.Replies = nil, nil
	if err := insertComment(ctx, tx, sessionID, c); err != nil {
		return Comment{}, err
	}

	if err := tx.Commit(); err != nil {
		return Comment{}, fmt.Errorf("gitreview: commit AddComment: %w", err)
	}
	s.changed(repoID, branch)
	return c, nil
}

// insertComment writes one comment row under c.ID, without its replies.
func insertComment(ctx context.Context, tx *sql.Tx, sessionID int64, c Comment) error {
	var anchorContent []byte
	if c.Origin == OriginWorking && len(c.AnchorContent) > 0 {
		var err error
		if anchorContent, err = Compress(c.AnchorContent); err != nil {
			return err
		}
	}
	var sentAt any
	if c.SentAt != nil {
		sentAt = c.SentAt.UnixMilli()
	}
	_, err := tx.ExecContext(ctx, `
		INSERT INTO review_comment
			(id, session_id, path, start_line, end_line, body, anchor_sha, anchor_blob_oid, created_at, kind, state, sent_at, origin, anchor_content)
		VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
	`, c.ID, sessionID, c.Path, c.Range.Start, c.Range.End, c.Body, c.AnchorSHA, c.AnchorBlobOID,
		c.CreatedAt.UnixMilli(), c.Kind, c.State, sentAt, c.Origin, anchorContent)
	if err != nil {
		return fmt.Errorf("gitreview: insert review_comment: %w", err)
	}
	return nil
}

func insertReply(ctx context.Context, tx *sql.Tx, commentID string, r Reply) error {
	_, err := tx.ExecContext(ctx,
		`INSERT INTO review_comment_reply (id, comment_id, author, body, created_at) VALUES (?, ?, ?, ?, ?)`,
		r.ID, commentID, r.Author, r.Body, r.At.UnixMilli())
	if err != nil {
		return fmt.Errorf("gitreview: insert review_comment_reply: %w", err)
	}
	return nil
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

// UnsentComments are the open comments no send has carried yet.
func (s *Store) UnsentComments(ctx context.Context, repoID, branch string) ([]Comment, error) {
	db, id, ok, err := s.session(ctx, repoID, branch)
	if err != nil {
		return nil, err
	}
	if !ok {
		return nil, nil
	}
	return queryComments(ctx, db, id, true)
}

func queryComments(ctx context.Context, db *sql.DB, sessionID int64, unsentOnly bool) ([]Comment, error) {
	replies, err := queryReplies(ctx, db, `c.session_id = ?`, sessionID)
	if err != nil {
		return nil, err
	}
	q := commentSelect + ` WHERE session_id = ?`
	if unsentOnly {
		q += ` AND state = 'open' AND sent_at IS NULL`
	}
	rows, err := db.QueryContext(ctx, q+` ORDER BY path, start_line, end_line, created_at, id`, sessionID)
	if err != nil {
		return nil, fmt.Errorf("gitreview: query review_comment: %w", err)
	}
	defer rows.Close()

	var out []Comment
	for rows.Next() {
		c, err := scanComment(rows.Scan)
		if err != nil {
			return nil, err
		}
		c.Replies = replies[c.ID]
		out = append(out, c)
	}
	if err := rows.Err(); err != nil {
		return nil, fmt.Errorf("gitreview: iterate review_comment: %w", err)
	}
	return out, nil
}

const commentSelect = `
	SELECT id, path, start_line, end_line, body, anchor_sha, anchor_blob_oid, created_at,
		kind, state, sent_at, origin, anchor_content
	FROM review_comment`

func scanComment(scan func(...any) error) (Comment, error) {
	var c Comment
	var createdAtMillis int64
	var sentAt sql.NullInt64
	var anchorContent []byte
	if err := scan(&c.ID, &c.Path, &c.Range.Start, &c.Range.End, &c.Body,
		&c.AnchorSHA, &c.AnchorBlobOID, &createdAtMillis,
		&c.Kind, &c.State, &sentAt, &c.Origin, &anchorContent); err != nil {
		return Comment{}, fmt.Errorf("gitreview: scan review_comment: %w", err)
	}
	c.CreatedAt = time.UnixMilli(createdAtMillis)
	if len(anchorContent) > 0 {
		var err error
		if c.AnchorContent, err = decompressAnchor(anchorContent); err != nil {
			return Comment{}, err
		}
	}
	if sentAt.Valid {
		t := time.UnixMilli(sentAt.Int64)
		c.SentAt = &t
	}
	return c, nil
}

// queryReplies loads the replies of the comments matching where (on alias c), by comment id.
func queryReplies(ctx context.Context, db *sql.DB, where string, arg any) (map[string][]Reply, error) {
	rows, err := db.QueryContext(ctx, `
		SELECT r.comment_id, r.id, r.author, r.body, r.created_at
		FROM review_comment_reply r JOIN review_comment c ON c.id = r.comment_id
		WHERE `+where+` ORDER BY r.created_at, r.id`, arg)
	if err != nil {
		return nil, fmt.Errorf("gitreview: query review_comment_reply: %w", err)
	}
	defer rows.Close()
	out := map[string][]Reply{}
	for rows.Next() {
		var commentID string
		var r Reply
		var at int64
		if err := rows.Scan(&commentID, &r.ID, &r.Author, &r.Body, &at); err != nil {
			return nil, fmt.Errorf("gitreview: scan review_comment_reply: %w", err)
		}
		r.At = time.UnixMilli(at)
		out[commentID] = append(out[commentID], r)
	}
	if err := rows.Err(); err != nil {
		return nil, fmt.Errorf("gitreview: iterate review_comment_reply: %w", err)
	}
	return out, nil
}

// CommentPlace is the repo and branch a comment is stored under.
func (s *Store) CommentPlace(ctx context.Context, id string) (repoID, branch string, ok bool, err error) {
	db, err := s.conn()
	if err != nil {
		return "", "", false, err
	}
	err = db.QueryRowContext(ctx, `
		SELECT s.repo_id, s.branch FROM review_comment c JOIN review_session s ON s.id = c.session_id WHERE c.id = ?
	`, id).Scan(&repoID, &branch)
	if errors.Is(err, sql.ErrNoRows) {
		return "", "", false, nil
	}
	if err != nil {
		return "", "", false, fmt.Errorf("gitreview: comment place: %w", err)
	}
	return repoID, branch, true, nil
}

// CommentedBranches lists the branches of the repo that hold a comment.
func (s *Store) CommentedBranches(ctx context.Context, repoID string) ([]string, error) {
	return s.branchNames(ctx, `
		SELECT DISTINCT s.branch FROM review_session s JOIN review_comment c ON c.session_id = s.id WHERE s.repo_id = ?
	`, repoID)
}

// SetCommentState reopens or addresses one comment; false when the id matches nothing in this
// session. Reopening clears sent_at, so the comment goes out with the next send.
func (s *Store) SetCommentState(ctx context.Context, repoID, branch string, id, state string) (bool, error) {
	return s.updateComment(ctx, repoID, branch,
		`state = ?, sent_at = CASE WHEN ? = 'open' THEN NULL ELSE sent_at END`, []any{state, state}, id)
}

// EditComment replaces body and kind; range, anchor, state and replies stay, and sent_at clears.
func (s *Store) EditComment(ctx context.Context, repoID, branch string, id, body, kind string) (bool, error) {
	return s.updateComment(ctx, repoID, branch, `body = ?, kind = ?, sent_at = NULL`, []any{body, kind}, id)
}

// AgentReply appends an agent's reply. It resolves only when asked and the comment is open and
// still as sent: an edit or reopen clears sent_at, so a reply to the old text never resolves the
// new one. The returned comment holds its state after the call.
func (s *Store) AgentReply(ctx context.Context, id, body string, resolve bool, at time.Time) (c Comment, resolved bool, err error) {
	repoID, branch, ok, err := s.CommentPlace(ctx, id)
	if err != nil {
		return Comment{}, false, err
	}
	if !ok {
		return Comment{}, false, ErrCommentNotFound
	}
	err = s.writeThread(ctx, repoID, branch, id, func(tx *sql.Tx) error {
		if err := insertReply(ctx, tx, id, Reply{ID: NewReplyID(), Author: AuthorAgent, Body: body, At: at}); err != nil {
			return err
		}
		if !resolve {
			return nil
		}
		res, err := tx.ExecContext(ctx,
			`UPDATE review_comment SET state = 'addressed' WHERE id = ? AND state = 'open' AND sent_at IS NOT NULL`, id)
		if err != nil {
			return fmt.Errorf("gitreview: resolve review_comment: %w", err)
		}
		n, err := res.RowsAffected()
		if err != nil {
			return fmt.Errorf("gitreview: read RowsAffected: %w", err)
		}
		resolved = n > 0
		return nil
	})
	if err != nil {
		return Comment{}, false, err
	}
	c, err = s.comment(ctx, repoID, branch, id)
	return c, resolved, err
}

// UserReply appends the owner's reply, reopens the comment and clears sent_at, so it goes out with
// the next send.
func (s *Store) UserReply(ctx context.Context, repoID, branch, id, body string, at time.Time) (Comment, error) {
	err := s.writeThread(ctx, repoID, branch, id, func(tx *sql.Tx) error {
		if err := insertReply(ctx, tx, id, Reply{ID: NewReplyID(), Author: AuthorUser, Body: body, At: at}); err != nil {
			return err
		}
		if _, err := tx.ExecContext(ctx, `UPDATE review_comment SET state = 'open', sent_at = NULL WHERE id = ?`, id); err != nil {
			return fmt.Errorf("gitreview: reopen review_comment: %w", err)
		}
		return nil
	})
	if err != nil {
		return Comment{}, err
	}
	// The reply is stored: a cancelled request must not report it as failed.
	return s.comment(context.WithoutCancel(ctx), repoID, branch, id)
}

// writeThread runs fn in one transaction on a comment of the session, ErrCommentNotFound otherwise.
func (s *Store) writeThread(ctx context.Context, repoID, branch, id string, fn func(*sql.Tx) error) error {
	db, err := s.conn()
	if err != nil {
		return err
	}
	tx, err := db.BeginTx(ctx, nil)
	if err != nil {
		return fmt.Errorf("gitreview: begin comment reply: %w", err)
	}
	defer func() { _ = tx.Rollback() }()
	var found int
	err = tx.QueryRowContext(ctx, `
		SELECT 1 FROM review_comment c JOIN review_session s ON s.id = c.session_id
		WHERE c.id = ? AND s.repo_id = ? AND s.branch = ?
	`, id, repoID, branch).Scan(&found)
	if errors.Is(err, sql.ErrNoRows) {
		return ErrCommentNotFound
	}
	if err != nil {
		return fmt.Errorf("gitreview: find review_comment: %w", err)
	}
	if err := fn(tx); err != nil {
		return err
	}
	if err := tx.Commit(); err != nil {
		return fmt.Errorf("gitreview: commit comment reply: %w", err)
	}
	s.changed(repoID, branch)
	return nil
}

func (s *Store) comment(ctx context.Context, repoID, branch, id string) (Comment, error) {
	cs, err := s.Comments(ctx, repoID, branch)
	if err != nil {
		return Comment{}, err
	}
	for _, c := range cs {
		if c.ID == id {
			return c, nil
		}
	}
	return Comment{}, ErrCommentNotFound
}

// RestoreComments replaces the session's comments with the given ones (replies, state and sent
// stamp included) in one transaction. An id stays unless missing or taken by another session.
func (s *Store) RestoreComments(ctx context.Context, repoID, branch string, comments []Comment) error {
	db, err := s.conn()
	if err != nil {
		return err
	}
	tx, err := db.BeginTx(ctx, nil)
	if err != nil {
		return fmt.Errorf("gitreview: begin RestoreComments: %w", err)
	}
	defer func() { _ = tx.Rollback() }()
	sessionID, err := upsertSession(ctx, tx, repoID, branch, time.Now().UnixMilli())
	if err != nil {
		return err
	}
	if _, err := tx.ExecContext(ctx, `DELETE FROM review_comment WHERE session_id = ?`, sessionID); err != nil {
		return fmt.Errorf("gitreview: clear review_comment: %w", err)
	}
	for _, c := range comments {
		if c.ID, err = freeID(ctx, tx, "review_comment", c.ID, NewCommentID); err != nil {
			return err
		}
		if c.Kind == "" {
			c.Kind = CommentKindChange
		}
		if c.Origin == "" {
			c.Origin = OriginCommit
		}
		if c.State == "" {
			c.State = CommentStateOpen
		}
		if err := insertComment(ctx, tx, sessionID, c); err != nil {
			return err
		}
		for _, r := range c.Replies {
			if r.ID, err = freeID(ctx, tx, "review_comment_reply", r.ID, NewReplyID); err != nil {
				return err
			}
			if err := insertReply(ctx, tx, c.ID, r); err != nil {
				return err
			}
		}
	}
	if err := tx.Commit(); err != nil {
		return fmt.Errorf("gitreview: commit RestoreComments: %w", err)
	}
	s.changed(repoID, branch)
	return nil
}

// freeID keeps id unless it is empty or a row of table (a package constant) holds it.
func freeID(ctx context.Context, tx *sql.Tx, table, id string, mint func() string) (string, error) {
	if id == "" {
		return mint(), nil
	}
	var found int
	err := tx.QueryRowContext(ctx, `SELECT 1 FROM `+table+` WHERE id = ?`, id).Scan(&found)
	if errors.Is(err, sql.ErrNoRows) {
		return id, nil
	}
	if err != nil {
		return "", fmt.Errorf("gitreview: check %s id: %w", table, err)
	}
	return mint(), nil
}

// SentComment names a comment as it went out; MarkSent stamps it only while the body and the owner's
// replies still match.
type SentComment struct {
	ID          string
	Body        string
	UserReplies int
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
		) AND (SELECT COUNT(*) FROM review_comment_reply WHERE comment_id = review_comment.id AND author = ?) = ?`,
			at.UnixMilli(), c.ID, c.Body, repoID, branch, AuthorUser, c.UserReplies); err != nil {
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
	db, err := s.conn()
	if err != nil {
		return false, err
	}
	args = append(append([]any{}, args...), id, repoID, branch)
	res, err := db.ExecContext(ctx, `UPDATE review_comment SET `+set+` WHERE id = ? AND session_id = (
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
