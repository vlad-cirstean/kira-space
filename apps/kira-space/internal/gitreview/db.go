package gitreview

import (
	"database/sql"
	"errors"
	"fmt"
	"path/filepath"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/config"
	"github.com/kirathecat/kira-studio/internal/sqlitex"
)

// DefaultPath is review.db's location under KIRA_SPACE_HOME: a separate SQLite file since its
// lifecycle (bulk blobs, aggressive TTL, PR-close purges) differs.
func DefaultPath() string {
	return filepath.Join(config.KiraSpaceHome(), "review.db")
}

// ErrStoreClosed is returned by every store call made after Close.
var ErrStoreClosed = errors.New("gitreview: store closed")

// ensureOpen opens review.db and the reaper lazily; a failure is not memoised, so the next request
// retries (a full home dir is transient).
func (s *Store) ensureOpen() error {
	s.openMu.Lock()
	defer s.openMu.Unlock()
	if s.closed {
		return ErrStoreClosed
	}
	if s.sqlDB != nil {
		return nil
	}

	if err := config.EnsureLayoutAt(filepath.Dir(s.path)); err != nil {
		return fmt.Errorf("gitreview: ensure layout: %w", err)
	}

	// sqlitex.Open applies the six startup pragmas of storage/db.go buildDSN, pings to create the
	// file and tightens it to 0600.
	sqlDB, err := sqlitex.Open(s.path)
	if err != nil {
		return fmt.Errorf("gitreview: %w", err)
	}

	if err := migrate(sqlDB); err != nil {
		_ = sqlDB.Close()
		return err
	}

	// The startup sweep uses the local sqlDB, not Store.sweep: ensureOpen holds openMu and conn()
	// would deadlock.
	if _, err := sweepDB(sqlDB, time.Now()); err != nil {
		_ = sqlDB.Close()
		return fmt.Errorf("gitreview: startup sweep: %w", err)
	}

	s.sqlDB = sqlDB
	s.startReaperLocked()
	return nil
}

// conn returns the lazily opened connection as a snapshot under openMu, since reading s.sqlDB after
// the lock released would race Close().
func (s *Store) conn() (*sql.DB, error) {
	if err := s.ensureOpen(); err != nil {
		return nil, err
	}
	s.openMu.Lock()
	db := s.sqlDB
	s.openMu.Unlock()
	if db == nil {
		return nil, ErrStoreClosed
	}
	return db, nil
}
