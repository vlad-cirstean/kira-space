package gitreview

import (
	"context"
	"database/sql"
	"errors"
	"fmt"
	"sync"
	"time"
)

// Store is review.db's whole surface; the file opens on the first call that needs it, so an idle
// instance never creates it.
type Store struct {
	path string

	openMu sync.Mutex
	sqlDB  *sql.DB

	reapStop chan struct{}
	reapDone chan struct{}
	closed   bool

	closeOnce sync.Once
	closeErr  error

	locks *keyedMutex

	// OnComments, when set before first use, runs after a comment write that changed rows, so every
	// window showing (repoID, branch) can refetch.
	OnComments func(repoID, branch string)
}

func (s *Store) changed(repoID, branch string) {
	if s.OnComments != nil {
		s.OnComments(repoID, branch)
	}
}

// SetPinned pins or unpins (repoID, branch): a pinned session survives the idle sweep and Purge;
// pinning creates the session row, unpinning never does.
func (s *Store) SetPinned(ctx context.Context, repoID, branch string, pinned bool) error {
	db, err := s.conn()
	if err != nil {
		return err
	}
	tx, err := db.BeginTx(ctx, nil)
	if err != nil {
		return fmt.Errorf("gitreview: begin SetPinned: %w", err)
	}
	defer func() { _ = tx.Rollback() }()
	v := 0
	if pinned {
		v = 1
		if _, err := upsertSession(ctx, tx, repoID, branch, time.Now().UnixMilli()); err != nil {
			return err
		}
	}
	if _, err := tx.ExecContext(ctx,
		`UPDATE review_session SET pinned = ? WHERE repo_id = ? AND branch = ?`, v, repoID, branch,
	); err != nil {
		return fmt.Errorf("gitreview: set pinned: %w", err)
	}
	return tx.Commit()
}

func NewStore(path string) *Store {
	return &Store{path: path, locks: newKeyedMutex()}
}

// Close stops the reaper and closes the DB; idempotent, concurrency-safe, safe when never opened.
func (s *Store) Close() error {
	s.closeOnce.Do(func() { s.closeErr = s.close() })
	return s.closeErr
}

func (s *Store) close() error {
	s.openMu.Lock()
	s.closed = true
	stop, done := s.reapStop, s.reapDone
	s.reapStop, s.reapDone = nil, nil
	s.openMu.Unlock()
	if stop != nil {
		close(stop)
		<-done
	}
	s.openMu.Lock()
	db := s.sqlDB
	s.sqlDB = nil
	s.openMu.Unlock()
	if db == nil {
		return nil
	}
	return db.Close()
}

// Lock takes the per-(repoID, branch, path) mutex review.mark holds across its read-diff-write; the
// entry is refcounted.
func (s *Store) Lock(repoID, branch, path string) func() {
	return s.locks.lock(repoID + "\x00" + branch + "\x00" + path)
}

type FileRecord struct {
	Path          string
	State         string // "full" | "partial"
	ReviewedAtSHA string
	ReviewedAt    time.Time
	BlobOID       string
	ContentKind   ContentKind
	ContentBytes  int         // UNCOMPRESSED length
	LineCount     int         // text only; 0 otherwise
	Ranges        []LineRange // snapshot coordinates (D10's invariant); empty when State == "full"
	// RemovalChecked is the tip blob oid last checked for removed reviewed lines; Records only.
	RemovalChecked string
}

// sessionID resolves (repoID, branch) to its review_session row id; false when none exists.
func sessionID(ctx context.Context, db *sql.DB, repoID, branch string) (int64, bool, error) {
	var id int64
	err := db.QueryRowContext(ctx,
		`SELECT id FROM review_session WHERE repo_id = ? AND branch = ?`, repoID, branch,
	).Scan(&id)
	if errors.Is(err, sql.ErrNoRows) {
		return 0, false, nil
	}
	if err != nil {
		return 0, false, fmt.Errorf("gitreview: read review_session: %w", err)
	}
	return id, true, nil
}

// session opens the DB and finds repoID/branch's session row; ok false when none.
func (s *Store) session(ctx context.Context, repoID, branch string) (db *sql.DB, id int64, ok bool, err error) {
	db, err = s.conn()
	if err != nil {
		return nil, 0, false, err
	}
	id, ok, err = sessionID(ctx, db, repoID, branch)
	return db, id, ok, err
}

// rangesForSession reads a session's ranges by path from table, a package constant never caller
// input.
func rangesForSession(ctx context.Context, db *sql.DB, table string, id int64) (map[string][]LineRange, error) {
	rows, err := db.QueryContext(ctx,
		`SELECT path, start_line, end_line FROM `+table+` WHERE session_id = ? ORDER BY path, start_line`,
		id,
	)
	if err != nil {
		return nil, fmt.Errorf("gitreview: query %s: %w", table, err)
	}
	defer rows.Close()

	out := make(map[string][]LineRange)
	for rows.Next() {
		var path string
		var r LineRange
		if err := rows.Scan(&path, &r.Start, &r.End); err != nil {
			return nil, fmt.Errorf("gitreview: scan %s: %w", table, err)
		}
		out[path] = append(out[path], r)
	}
	if err := rows.Err(); err != nil {
		return nil, fmt.Errorf("gitreview: iterate %s: %w", table, err)
	}
	return out, nil
}

func pathRanges(ctx context.Context, db *sql.DB, id int64, path string) ([]LineRange, error) {
	rows, err := db.QueryContext(ctx,
		`SELECT start_line, end_line FROM review_range WHERE session_id = ? AND path = ? ORDER BY start_line`,
		id, path,
	)
	if err != nil {
		return nil, fmt.Errorf("gitreview: query review_range: %w", err)
	}
	defer rows.Close()

	var out []LineRange
	for rows.Next() {
		var r LineRange
		if err := rows.Scan(&r.Start, &r.End); err != nil {
			return nil, fmt.Errorf("gitreview: scan review_range: %w", err)
		}
		out = append(out, r)
	}
	if err := rows.Err(); err != nil {
		return nil, fmt.Errorf("gitreview: iterate review_range: %w", err)
	}
	return out, nil
}

// Records returns every record for (repoID, branch) by path, without the content column: selecting
// the BLOB would read megabytes.
func (s *Store) Records(ctx context.Context, repoID, branch string) (map[string]FileRecord, error) {
	return loadRecords(ctx, s, repoID, branch, recordTables{
		files:  "review_file",
		ranges: "review_range",
		cols:   "path, state, reviewed_at_sha, reviewed_at, blob_oid, content_kind, content_bytes, line_count, removal_checked",
	}, func(rows *sql.Rows) (string, FileRecord, error) {
		var rec FileRecord
		var reviewedAtMillis int64
		var kind string
		if err := rows.Scan(&rec.Path, &rec.State, &rec.ReviewedAtSHA, &reviewedAtMillis,
			&rec.BlobOID, &kind, &rec.ContentBytes, &rec.LineCount, &rec.RemovalChecked); err != nil {
			return "", rec, err
		}
		rec.ReviewedAt = time.UnixMilli(reviewedAtMillis)
		rec.ContentKind = ContentKind(kind)
		return rec.Path, rec, nil
	}, func(rec *FileRecord, r []LineRange) { rec.Ranges = r })
}

// recordTables names a session's file table, its range table and the file columns to select; all
// package constants, never caller input.
type recordTables struct{ files, ranges, cols string }

// loadRecords reads every file row of the (repoID, branch) session through scan, then attaches the
// session's ranges by path.
func loadRecords[T any](ctx context.Context, s *Store, repoID, branch string, t recordTables,
	scan func(*sql.Rows) (string, T, error), setRanges func(*T, []LineRange)) (map[string]T, error) {
	db, id, ok, err := s.session(ctx, repoID, branch)
	if err != nil {
		return nil, err
	}
	if !ok {
		return map[string]T{}, nil
	}
	rows, err := db.QueryContext(ctx, `SELECT `+t.cols+` FROM `+t.files+` WHERE session_id = ?`, id)
	if err != nil {
		return nil, fmt.Errorf("gitreview: query %s: %w", t.files, err)
	}
	out := make(map[string]T)
	for rows.Next() {
		path, rec, err := scan(rows)
		if err != nil {
			rows.Close()
			return nil, fmt.Errorf("gitreview: scan %s: %w", t.files, err)
		}
		out[path] = rec
	}
	if err := rows.Err(); err != nil {
		rows.Close()
		return nil, fmt.Errorf("gitreview: iterate %s: %w", t.files, err)
	}
	rows.Close()

	ranges, err := rangesForSession(ctx, db, t.ranges, id)
	if err != nil {
		return nil, err
	}
	for path, rec := range out {
		setRanges(&rec, ranges[path])
		out[path] = rec
	}
	return out, nil
}

// Record returns one path's record, and its decompressed content when ContentKind is "text".
func (s *Store) Record(ctx context.Context, repoID, branch, path string) (rec FileRecord, content []byte, found bool, err error) {
	db, id, ok, err := s.session(ctx, repoID, branch)
	if err != nil {
		return FileRecord{}, nil, false, err
	}
	if !ok {
		return FileRecord{}, nil, false, nil
	}

	var reviewedAtMillis int64
	var kind string
	var compressed []byte
	row := db.QueryRowContext(ctx, `
		SELECT path, state, reviewed_at_sha, reviewed_at, blob_oid, content_kind, content_bytes, line_count, content
		FROM review_file WHERE session_id = ? AND path = ?`, id, path)
	if scanErr := row.Scan(&rec.Path, &rec.State, &rec.ReviewedAtSHA, &reviewedAtMillis,
		&rec.BlobOID, &kind, &rec.ContentBytes, &rec.LineCount, &compressed); scanErr != nil {
		if errors.Is(scanErr, sql.ErrNoRows) {
			return FileRecord{}, nil, false, nil
		}
		return FileRecord{}, nil, false, fmt.Errorf("gitreview: query review_file: %w", scanErr)
	}
	rec.ReviewedAt = time.UnixMilli(reviewedAtMillis)
	rec.ContentKind = ContentKind(kind)

	rec.Ranges, err = pathRanges(ctx, db, id, path)
	if err != nil {
		return FileRecord{}, nil, false, err
	}

	if rec.ContentKind == ContentText && compressed != nil {
		content, err = Decompress(compressed, rec.ContentBytes)
		if err != nil {
			return FileRecord{}, nil, false, err
		}
	}
	return rec, content, true, nil
}

// upsertSession creates (repoID, branch)'s review_session row on first record, else bumps
// last_used_at.
func upsertSession(ctx context.Context, tx *sql.Tx, repoID, branch string, nowMillis int64) (int64, error) {
	if _, err := tx.ExecContext(ctx, `
		INSERT INTO review_session (repo_id, branch, created_at, last_used_at) VALUES (?, ?, ?, ?)
		ON CONFLICT (repo_id, branch) DO UPDATE SET last_used_at = excluded.last_used_at
	`, repoID, branch, nowMillis, nowMillis); err != nil {
		return 0, fmt.Errorf("gitreview: upsert review_session: %w", err)
	}
	// LastInsertId is reliable only for a real INSERT, not the ON CONFLICT UPDATE arm: read the id
	// back.
	var id int64
	if err := tx.QueryRowContext(ctx,
		`SELECT id FROM review_session WHERE repo_id = ? AND branch = ?`, repoID, branch,
	).Scan(&id); err != nil {
		return 0, fmt.Errorf("gitreview: read review_session id: %w", err)
	}
	return id, nil
}

type PutItem struct {
	Rec     FileRecord
	Content []byte
}

func (s *Store) Put(ctx context.Context, repoID, branch string, rec FileRecord, content []byte) error {
	return s.PutMany(ctx, repoID, branch, []PutItem{{Rec: rec, Content: content}})
}

// PutMany replaces every item's record and ranges in one transaction; ranges are normalized to
// snapshot coordinates.
func (s *Store) PutMany(ctx context.Context, repoID, branch string, items []PutItem) error {
	if len(items) == 0 {
		return nil
	}
	db, err := s.conn()
	if err != nil {
		return err
	}

	compressed := make([][]byte, len(items))
	for i, it := range items {
		if it.Rec.ContentKind == ContentText {
			if compressed[i], err = Compress(it.Content); err != nil {
				return err
			}
		}
	}

	tx, err := db.BeginTx(ctx, nil)
	if err != nil {
		return fmt.Errorf("gitreview: begin Put: %w", err)
	}
	defer func() { _ = tx.Rollback() }() // no-op once Commit has succeeded

	id, err := upsertSession(ctx, tx, repoID, branch, time.Now().UnixMilli())
	if err != nil {
		return err
	}

	upsert, err := tx.PrepareContext(ctx, `
		INSERT INTO review_file
			(session_id, path, state, reviewed_at_sha, reviewed_at, blob_oid, content_kind, content_bytes, line_count, content)
		VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
		ON CONFLICT (session_id, path) DO UPDATE SET
			state = excluded.state, reviewed_at_sha = excluded.reviewed_at_sha, reviewed_at = excluded.reviewed_at,
			blob_oid = excluded.blob_oid, content_kind = excluded.content_kind,
			content_bytes = excluded.content_bytes, line_count = excluded.line_count, content = excluded.content,
			removal_checked = ''
	`)
	if err != nil {
		return fmt.Errorf("gitreview: prepare upsert review_file: %w", err)
	}
	defer upsert.Close()
	clearRanges, err := tx.PrepareContext(ctx, `DELETE FROM review_range WHERE session_id = ? AND path = ?`)
	if err != nil {
		return fmt.Errorf("gitreview: prepare clear review_range: %w", err)
	}
	defer clearRanges.Close()
	insert, err := tx.PrepareContext(ctx,
		`INSERT INTO review_range (session_id, path, start_line, end_line) VALUES (?, ?, ?, ?)`)
	if err != nil {
		return fmt.Errorf("gitreview: prepare insert review_range: %w", err)
	}
	defer insert.Close()

	for i, it := range items {
		rec := it.Rec
		if _, err := upsert.ExecContext(ctx, id, rec.Path, rec.State, rec.ReviewedAtSHA, rec.ReviewedAt.UnixMilli(),
			rec.BlobOID, string(rec.ContentKind), rec.ContentBytes, rec.LineCount, compressed[i]); err != nil {
			return fmt.Errorf("gitreview: upsert review_file: %w", err)
		}
		if _, err := clearRanges.ExecContext(ctx, id, rec.Path); err != nil {
			return fmt.Errorf("gitreview: clear review_range: %w", err)
		}
		for _, r := range Normalize(rec.Ranges) {
			if _, err := insert.ExecContext(ctx, id, rec.Path, r.Start, r.End); err != nil {
				return fmt.Errorf("gitreview: insert review_range: %w", err)
			}
		}
	}

	return tx.Commit()
}

// Delete removes one path's record and its ranges by cascade; an empty session is the reaper's
// business.
func (s *Store) Delete(ctx context.Context, repoID, branch, path string) error {
	db, id, ok, err := s.session(ctx, repoID, branch)
	if err != nil || !ok {
		return err
	}
	if _, err := db.ExecContext(ctx,
		`DELETE FROM review_file WHERE session_id = ? AND path = ?`, id, path,
	); err != nil {
		return fmt.Errorf("gitreview: delete review_file: %w", err)
	}
	return nil
}

func (s *Store) Touch(ctx context.Context, repoID, branch string) error {
	db, err := s.conn()
	if err != nil {
		return err
	}
	if _, err := db.ExecContext(ctx,
		`UPDATE review_session SET last_used_at = ? WHERE repo_id = ? AND branch = ?`,
		time.Now().UnixMilli(), repoID, branch,
	); err != nil {
		return fmt.Errorf("gitreview: touch review_session: %w", err)
	}
	return nil
}

// keyedMutex is a refcounted mutex per key for review.mark.
type keyedMutex struct {
	mu    sync.Mutex
	locks map[string]*refCountedMutex
}

type refCountedMutex struct {
	mu   sync.Mutex
	refs int
}

func newKeyedMutex() *keyedMutex {
	return &keyedMutex{locks: make(map[string]*refCountedMutex)}
}

// lock blocks until key's mutex is held and returns its release func; different keys never contend.
func (k *keyedMutex) lock(key string) func() {
	k.mu.Lock()
	entry, ok := k.locks[key]
	if !ok {
		entry = &refCountedMutex{}
		k.locks[key] = entry
	}
	entry.refs++
	k.mu.Unlock()

	entry.mu.Lock()

	var once sync.Once
	return func() {
		once.Do(func() {
			entry.mu.Unlock()
			k.mu.Lock()
			entry.refs--
			if entry.refs == 0 {
				delete(k.locks, key)
			}
			k.mu.Unlock()
		})
	}
}

// AdoptSession renames the session of branch spelling from to to when only from has one, so a
// branch that gains or loses a local ref keeps its comments, marks and pin. Both there: unchanged.
func (s *Store) AdoptSession(ctx context.Context, repoID, from, to string) error {
	if from == to {
		return nil
	}
	db, err := s.conn()
	if err != nil {
		return err
	}
	if _, ok, err := sessionID(ctx, db, repoID, from); err != nil || !ok {
		return err
	}
	if _, err := db.ExecContext(ctx, `UPDATE review_session SET branch = ? WHERE repo_id = ? AND branch = ?
		AND NOT EXISTS (SELECT 1 FROM review_session WHERE repo_id = ? AND branch = ?)`,
		to, repoID, from, repoID, to); err != nil {
		return fmt.Errorf("gitreview: adopt review_session: %w", err)
	}
	s.changed(repoID, to)
	return nil
}
