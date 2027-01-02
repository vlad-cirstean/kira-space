package repos_test

import (
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage"
)

// newCoreRepos is kira.db, for the tests of the core's tables.
func newCoreRepos(t *testing.T) *storage.DB {
	t.Helper()
	t.Setenv("KIRA_SPACE_HOME", t.TempDir())
	db, err := storage.Open()
	if err != nil {
		t.Fatalf("storage.Open: %v", err)
	}
	t.Cleanup(func() { _ = db.Close() })
	return db
}
