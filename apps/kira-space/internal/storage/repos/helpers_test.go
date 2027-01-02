package repos_test

import (
	"database/sql"
	"testing"

	"github.com/kirathecat/kira-studio/internal/kiratime"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/datastore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
)

func newRepos(t *testing.T) *sql.DB {
	t.Helper()
	db, err := datastore.Open(t.TempDir())
	if err != nil {
		t.Fatalf("datastore.Open: %v", err)
	}
	t.Cleanup(func() { _ = db.Close() })
	return db
}

func newFilterHistoryRepo(t *testing.T) *repos.FilterHistoryRepo {
	return &repos.FilterHistoryRepo{DB: newRepos(t)}
}

func newMetadataCacheRepo(t *testing.T) *repos.MetadataCacheRepo {
	return &repos.MetadataCacheRepo{DB: newRepos(t)}
}

// seedConnection inserts a minimal connections row for tests referencing connID by foreign key.
func seedConnection(t *testing.T, db *sql.DB, connID string) {
	t.Helper()
	now := kiratime.NowMs()
	if _, err := db.Exec(
		`INSERT INTO connections (id, name, kind, color, mode, read_only, created_at, updated_at, sort_order)
		 VALUES (?, ?, 'postgres', 'blue', 'fields', 0, ?, ?, 0)`,
		connID, connID, now, now,
	); err != nil {
		t.Fatalf("seedConnection(%s): %v", connID, err)
	}
}
