package repos

import (
	"database/sql"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage"
)

// corePlanDB is kira.db, for the query plans of the core's tables.
func corePlanDB(t *testing.T) *sql.DB {
	t.Helper()
	db, err := storage.OpenAt(t.TempDir())
	if err != nil {
		t.Fatalf("OpenAt: %v", err)
	}
	t.Cleanup(func() { _ = db.Close() })
	return db.DB
}
