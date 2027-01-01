package wireapp

import (
	"database/sql"
	"os"
	"path/filepath"
	"runtime"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/internal/flowtest"
	"github.com/kirathecat/kira-studio/internal/sqlitex"
)

// ConfigDir is the config folder of one module.
func (a *App) ConfigDir(module string) string {
	return filepath.Join(a.SpaceHome, "config", module)
}

// openDB opens the app's database with one of sqlitex's openers.
func (a *App) openDB(t testing.TB, open func(string) (*sql.DB, error)) *sql.DB {
	t.Helper()
	db, err := open(filepath.Join(a.SpaceHome, "kira.db"))
	if err != nil {
		t.Fatal(err)
	}
	return db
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
