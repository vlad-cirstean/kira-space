package seedhome_test

import (
	"database/sql"
	"fmt"
	"os"
	"path/filepath"
	"slices"
	"sort"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/internal/sqlitex"
)

// row is one row to insert; a column the tag's schema does not have is left out, so one list
// serves every version.
type row map[string]any

type filler struct {
	t       *testing.T
	db      *sql.DB
	version int
	now     int64
	bySQL   map[string]bool
}

func openFill(t *testing.T, path string) *filler {
	t.Helper()
	db, err := sqlitex.Open(path)
	if err != nil {
		t.Fatal(err)
	}
	f := &filler{t: t, db: db, now: time.Now().UnixMilli(), bySQL: map[string]bool{}}
	if err := db.QueryRow(`SELECT version FROM schema_version`).Scan(&f.version); err != nil {
		t.Fatal(err)
	}
	return f
}

func (f *filler) columns(table string) map[string]bool {
	f.t.Helper()
	rows, err := f.db.Query(`SELECT name FROM pragma_table_info(?)`, table)
	if err != nil {
		f.t.Fatal(err)
	}
	defer rows.Close()
	out := map[string]bool{}
	for rows.Next() {
		var name string
		if err := rows.Scan(&name); err != nil {
			f.t.Fatal(err)
		}
		out[name] = true
	}
	return out
}

func (f *filler) insert(table string, r row) {
	f.t.Helper()
	have := f.columns(table)
	if len(have) == 0 {
		return
	}
	var cols []string
	for c := range r {
		if have[c] {
			cols = append(cols, c)
		}
	}
	sort.Strings(cols)
	args := make([]any, len(cols))
	for i, c := range cols {
		args[i] = r[c]
	}
	q := fmt.Sprintf(`INSERT INTO %q (%s) VALUES (%s)`, table, strings.Join(cols, ","), strings.TrimSuffix(strings.Repeat("?,", len(cols)), ","))
	if _, err := f.db.Exec(q, args...); err != nil {
		f.t.Fatalf("insert into %s: %v", table, err)
	}
	f.bySQL[table] = true
}

func (f *filler) exec(q string, args ...any) {
	f.t.Helper()
	if _, err := f.db.Exec(q, args...); err != nil {
		f.t.Fatalf("%s: %v", q, err)
	}
}

func (f *filler) one(q string, args ...any) string {
	f.t.Helper()
	var s sql.NullString
	if err := f.db.QueryRow(q, args...).Scan(&s); err != nil {
		f.t.Fatalf("%s: %v", q, err)
	}
	return s.String
}

func (f *filler) count(table string) int {
	f.t.Helper()
	var n int
	if err := f.db.QueryRow(fmt.Sprintf(`SELECT count(*) FROM %q`, table)).Scan(&n); err != nil {
		f.t.Fatal(err)
	}
	return n
}

// finish writes the tables filled here, stores the root as a placeholder and folds the WAL in.
func (f *filler) finish(out, root string) {
	f.t.Helper()
	names := make([]string, 0, len(f.bySQL))
	for n := range f.bySQL {
		names = append(names, n)
	}
	slices.Sort(names)
	file, err := os.OpenFile(out, os.O_APPEND|os.O_CREATE|os.O_WRONLY, 0o600)
	if err != nil {
		f.t.Fatal(err)
	}
	defer file.Close()
	for _, n := range names {
		fmt.Fprintln(file, n)
	}
	f.exec(`PRAGMA foreign_keys = OFF`)
	tables, err := f.db.Query(`SELECT m.name, p.name FROM sqlite_master m, pragma_table_info(m.name) p WHERE m.type = 'table' AND p.type = 'TEXT'`)
	if err != nil {
		f.t.Fatal(err)
	}
	var cols [][2]string
	for tables.Next() {
		var c [2]string
		if err := tables.Scan(&c[0], &c[1]); err != nil {
			f.t.Fatal(err)
		}
		cols = append(cols, c)
	}
	tables.Close()
	for _, c := range cols {
		f.exec(fmt.Sprintf(`UPDATE %q SET %q = replace(%q, ?, '@KIRA_ROOT@') WHERE instr(%q, ?) > 0`, c[0], c[1], c[1], c[1]), root, root)
	}
	f.exec(`VACUUM`)
	f.exec(`PRAGMA wal_checkpoint(TRUNCATE)`)
	if err := f.db.Close(); err != nil {
		f.t.Fatal(err)
	}
}

func fillHome(t *testing.T, spaceHome, root string, taskIDs []string) {
	t.Helper()
	sqlList := filepath.Join(os.Getenv("KIRA_SEED_OUT"), "sql-tables.txt")
	k := openFill(t, filepath.Join(spaceHome, "kira.db"))
	fillKira(k, taskIDs)
	k.finish(sqlList, root)
	r := openFill(t, filepath.Join(spaceHome, "review.db"))
	fillReview(r)
	r.finish(sqlList, root)
	writeExtras(t, spaceHome)
}

// writeExtras adds the files no database row covers: a runner folder of an earlier version.
func writeExtras(t *testing.T, spaceHome string) {
	t.Helper()
	dir := filepath.Join(spaceHome, "runner", "0.3.0")
	if err := os.MkdirAll(dir, 0o700); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(dir, "NOTE"), []byte("Invented runner folder of an earlier version.\n"), 0o600); err != nil {
		t.Fatal(err)
	}
}
