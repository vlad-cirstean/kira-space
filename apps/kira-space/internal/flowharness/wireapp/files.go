package wireapp

import (
	"database/sql"
	"errors"
	"os"
	"path/filepath"
	"runtime"
	"slices"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/internal/flowtest"
	"github.com/kirathecat/kira-studio/internal/sqlitex"
)

// ConfigDir is the config folder of one module.
func (a *App) ConfigDir(module string) string {
	return filepath.Join(a.SpaceHome, "config", module)
}

// openDB opens the app's database with one of sqlitex's openers. Split, that is the block's
// data.db with the core's kira.db attached as core: a name is looked up in data.db first, so a test
// that means the core's rows of a table both files have says core.
func (a *App) openDB(t testing.TB, open func(string) (*sql.DB, error)) *sql.DB {
	t.Helper()
	path := filepath.Join(a.SpaceHome, "kira.db")
	if a.backend.kind == backendSplit {
		path = filepath.Join(a.SpaceHome, "data.db")
	}
	db, err := open(path)
	if err != nil {
		t.Fatal(err)
	}
	if a.backend.kind == backendSplit {
		if _, err := db.Exec("ATTACH DATABASE ? AS core", filepath.Join(a.SpaceHome, "kira.db")); err != nil {
			t.Fatal(err)
		}
	}
	return db
}

// splitTables are the tables whose rows each side owns part of.
var splitTables = []string{"secret_values", "config_last_valid", "runner_grants", "schema_version"}

// checkCoreWroteNoBlockRow fails the test when kira.db holds a row of a table that is the block's.
func (a *App) checkCoreWroteNoBlockRow() {
	if _, err := os.Stat(filepath.Join(a.SpaceHome, "data.db")); err != nil {
		return
	}
	a.ReadDB(func(db *sql.DB) {
		rows, err := db.Query("SELECT name FROM main.sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'")
		if err != nil {
			a.t.Error(err)
			return
		}
		var tables []string
		for rows.Next() {
			var name string
			if err := rows.Scan(&name); err != nil {
				a.t.Error(err)
			}
			if !slices.Contains(splitTables, name) {
				tables = append(tables, name)
			}
		}
		if err := errors.Join(rows.Err(), rows.Close()); err != nil {
			a.t.Error(err)
		}
		for _, table := range tables {
			var count int
			// The name comes from data.db's own schema.
			if err := db.QueryRow(`SELECT count(*) FROM core."` + table + `"`).Scan(&count); err != nil || count != 0 {
				a.t.Errorf("the core's kira.db holds %d rows of the block's table %s (%v)", count, table, err)
			}
		}
	})
}

// ReadDB runs fn on a read-only connection to the app's database, the backend running or not.
func (a *App) ReadDB(fn func(*sql.DB)) {
	a.t.Helper()
	db := a.openDB(a.t, sqlitex.OpenReadOnly)
	defer db.Close()
	fn(db)
}

func (a *App) NewRepo(name string) *rig.Repo {
	a.t.Helper()
	return rig.NewRepo(a.t, filepath.Join(a.Work, name))
}

func (a *App) NewBare(name string) *rig.Bare {
	a.t.Helper()
	return rig.BareRemote(a.t, filepath.Join(a.Work, name+".git"))
}

func (a *App) NewHistory(name string, spec rig.HistorySpec) *rig.Repo {
	a.t.Helper()
	return rig.History(a.t, filepath.Join(a.Work, name), spec)
}

// ContractOption tunes Contract; see flowtest.Contract.
type ContractOption = flowtest.ContractOption

// Contract compares got with key in apps/kira-space/tests/contract/<scenario>.json, or writes it
// under KIRA_CONTRACT=write, which only the go and reference backends may.
func (a *App) Contract(t testing.TB, scenario, key string, got any, opts ...ContractOption) {
	t.Helper()
	if os.Getenv(flowtest.EnvContract) == "write" && a.backend.kind != backendGo && a.backend.kind != backendReference {
		t.Fatalf("%s=write needs the go or reference backend, not %s", flowtest.EnvContract, a.backend.kind)
	}
	repl := append([]ContractOption{
		flowtest.Replace(a.Work, "<work>"), flowtest.Replace(a.BinDir, "<bin>"),
		flowtest.Replace(a.FakeDir, "<fake>"), flowtest.Replace(a.SpaceHome, "<space>"),
		flowtest.Replace(a.Home, "<home>"), flowtest.Replace(a.Root, "<tmp>"),
		// Plan order revs hash random task ids.
		flowtest.Mask("orderRev"),
	}, opts...)
	_, file, _, _ := runtime.Caller(0)
	dir := filepath.Join(filepath.Dir(file), "..", "..", "..", "tests", "contract")
	flowtest.Contract(t, dir, scenario, key, got, repl...)
}

// ContractEvent stores ev's payload under key "event:<channel>".
func (a *App) ContractEvent(t testing.TB, scenario string, ev Event, opts ...ContractOption) {
	t.Helper()
	a.Contract(t, scenario, "event:"+ev.Channel, ev.Data, opts...)
}
