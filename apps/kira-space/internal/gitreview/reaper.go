package gitreview

import (
	"context"
	"database/sql"
	"fmt"
	"time"
)

// IdleTTL: a review session untouched this long is reclaimed; returning later starts clean by
// design.
const IdleTTL = 14 * 24 * time.Hour

// sweepPeriod is the reaper tick: one sweep at open (ensureOpen), then hourly.
const sweepPeriod = time.Hour

// sweepDB deletes sessions last used before now-IdleTTL (rows cascade) and vacuums incrementally;
// free, so ensureOpen can call it on its fresh connection.
func sweepDB(db *sql.DB, now time.Time) (removed int, err error) {
	cutoff := now.Add(-IdleTTL).UnixMilli()
	res, err := db.Exec(`DELETE FROM review_session WHERE last_used_at < ? AND pinned = 0`, cutoff)
	if err != nil {
		return 0, fmt.Errorf("gitreview: sweep: %w", err)
	}
	n, err := res.RowsAffected()
	if err != nil {
		return 0, fmt.Errorf("gitreview: sweep rows affected: %w", err)
	}
	if n > 0 {
		if _, err := db.Exec(`PRAGMA incremental_vacuum`); err != nil {
			return int(n), fmt.Errorf("gitreview: incremental_vacuum: %w", err)
		}
	}
	return int(n), nil
}

// sweep is sweepDB over the store's lazily opened connection.
func (s *Store) sweep(now time.Time) (int, error) {
	db, err := s.conn()
	if err != nil {
		return 0, err
	}
	return sweepDB(db, now)
}

// Purge removes every unpinned row for (repoID, branch) at once, idle or not: the eager purge on PR
// closed or merged.
func (s *Store) Purge(ctx context.Context, repoID, branch string) error {
	db, err := s.conn()
	if err != nil {
		return err
	}
	res, err := db.ExecContext(ctx, `DELETE FROM review_session WHERE repo_id = ? AND branch = ? AND pinned = 0`, repoID, branch)
	if err != nil {
		return fmt.Errorf("gitreview: purge: %w", err)
	}
	n, err := res.RowsAffected()
	if err != nil {
		return fmt.Errorf("gitreview: purge rows affected: %w", err)
	}
	if n > 0 {
		if _, err := db.ExecContext(ctx, `PRAGMA incremental_vacuum`); err != nil {
			return fmt.Errorf("gitreview: incremental_vacuum: %w", err)
		}
	}
	return nil
}

// Branches is the read-only seam: every branch with a stored review_session row for repoID; the
// post-fetch re-resolve pass purges through Purge.
func (s *Store) Branches(ctx context.Context, repoID string) ([]string, error) {
	return s.branchNames(ctx, `SELECT branch FROM review_session WHERE repo_id = ?`, repoID)
}

// branchNames reads the one branch column of a per-repo query.
func (s *Store) branchNames(ctx context.Context, query, repoID string) ([]string, error) {
	db, err := s.conn()
	if err != nil {
		return nil, err
	}
	rows, err := db.QueryContext(ctx, query, repoID)
	if err != nil {
		return nil, fmt.Errorf("gitreview: query branches: %w", err)
	}
	defer rows.Close()

	var branches []string
	for rows.Next() {
		var branch string
		if err := rows.Scan(&branch); err != nil {
			return nil, fmt.Errorf("gitreview: scan branch: %w", err)
		}
		branches = append(branches, branch)
	}
	if err := rows.Err(); err != nil {
		return nil, fmt.Errorf("gitreview: iterate branches: %w", err)
	}
	return branches, nil
}

// startReaperLocked launches the hourly sweep ticker, one goroutine per store, joined by Close; the
// caller holds openMu.
func (s *Store) startReaperLocked() {
	stop := make(chan struct{})
	done := make(chan struct{})
	s.reapStop = stop
	s.reapDone = done
	go func() {
		defer close(done)
		ticker := time.NewTicker(sweepPeriod)
		defer ticker.Stop()
		for {
			select {
			case <-stop:
				return
			case <-ticker.C:
				// Best-effort: a failed sweep has no caller; the next tick retries.
				_, _ = s.sweep(time.Now())
			}
		}
	}()
}
