package testsupport

import (
	"database/sql"
	"os"
	"path/filepath"
	"strconv"
	"testing"
	"time"

	_ "modernc.org/sqlite"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

const bigRowsSqlite = 1_000_000

// SqliteFixture is a temp-file fixture, not a container.
type SqliteFixture struct {
	Path   string
	Dir    string
	Config model.ResolvedConnectionConfig
}

var sqliteMemo fixture[SqliteFixture]

const sqliteDatabaseFile = "kira_test.sqlite"

// StartSqlite needs no Docker gate. Memoized like every fixture: termination happens once from TestMain, never a test's
// t.Cleanup.
func StartSqlite(t *testing.T) *SqliteFixture {
	t.Helper()
	f, err := sqliteMemo.get(startSqlite)
	if err != nil {
		t.Fatalf("sqlite fixture: %v", err)
	}
	return f
}

// StopSqlite removes the memoized temp directory; call once from TestMain after m.Run().
func StopSqlite() {
	sqliteMemo.stop(func(f *SqliteFixture) { _ = os.RemoveAll(f.Dir) })
}

func startSqlite() (*SqliteFixture, error) {
	dir, err := os.MkdirTemp("", "kira-sqlite-")
	if err != nil {
		return nil, err
	}
	path := filepath.Join(dir, sqliteDatabaseFile)

	seedPath := filepath.Join(repoRoot(), "packages", "db-fixtures", "fixtures", "0009_sqlite_seed.sql")
	seedSQL, err := os.ReadFile(seedPath)
	if err != nil {
		return nil, err
	}

	// Plain create-if-missing DSN, not the adapter's mode=ro/mode=rw: this fixture creates the file, the one place creating a
	// database on open is wanted.
	db, err := sql.Open("sqlite", "file:"+path)
	if err != nil {
		return nil, err
	}
	defer db.Close()

	if _, err := db.Exec(string(seedSQL)); err != nil {
		return nil, err
	}
	// One WITH RECURSIVE CTE inserts all 1,000,000 rows directly: no chunking or PRAGMA change, unlike MariaDB's seq_1_to_N or
	// MySQL's chunked digits join.
	bigRowsSQL := `WITH RECURSIVE seq(n) AS (
		SELECT 1
		UNION ALL
		SELECT n + 1 FROM seq WHERE n < ` + strconv.Itoa(bigRowsSqlite) + `
	)
	INSERT INTO big_rows (id, payload)
	SELECT n, hex(randomblob(16)) FROM seq`
	if _, err := db.Exec(bigRowsSQL); err != nil {
		return nil, err
	}
	// ANALYZE on big_rows only: every other table keeps no sqlite_stat1 row, which the null-estimate scenario needs.
	if _, err := db.Exec("ANALYZE big_rows"); err != nil {
		return nil, err
	}

	now := time.Now().UTC().Format(time.RFC3339Nano)
	cfg := model.ResolvedConnectionConfig{
		ID: "test-sqlite", SortOrder: 0, CreatedAt: now, UpdatedAt: now,
		Name: "Test SQLite", Kind: "sqlite", Color: "violet", Mode: "fields", ReadOnly: false,
		Database: Strp(path), Options: map[string]any{},
	}
	return &SqliteFixture{Path: path, Dir: dir, Config: cfg}, nil
}
