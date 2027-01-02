package oldhome

import (
	"maps"
	"path/filepath"
	"regexp"
	"slices"
	"strconv"
	"testing"

	"github.com/kirathecat/kira-studio/internal/sqlitex"
)

// The one path to move with the .sql files.
var migrationDirs = map[string]string{
	"kira.db":   "apps/kira-space-gpui/crates/kira-svc-store/migrations/kira",
	"review.db": "apps/kira-space-gpui/crates/kira-svc-store/migrations/review",
}

var baselines = map[string]int{"kira.db": 140, "review.db": 8}

func TestEveryStepHasAnEntry(t *testing.T) {
	root, err := RepoRoot()
	if err != nil {
		t.Fatal(err)
	}
	for db, dir := range migrationDirs {
		files, err := filepath.Glob(filepath.Join(root, dir, "*.sql"))
		if err != nil || len(files) == 0 {
			t.Fatalf("no .sql files in %s: %v", dir, err)
		}
		var want, got []int
		for _, f := range files {
			v, err := strconv.Atoi(regexp.MustCompile(`^\d+`).FindString(filepath.Base(f)))
			if err != nil {
				t.Fatal(err)
			}
			if v > baselines[db] {
				want = append(want, v)
			}
		}
		for _, s := range SQLSteps {
			if s.DB == db {
				got = append(got, s.Version)
				if s.ID != strconv.Itoa(s.Version) {
					t.Errorf("step %s of %s has version %d", s.ID, db, s.Version)
				}
			}
		}
		slices.Sort(want)
		if !slices.Equal(got, want) {
			t.Errorf("%s: entries %v, .sql steps %v", db, got, want)
		}
	}
}

func sample() *State {
	return &State{
		Versions: map[string]int{"kira.db": 156},
		Files:    map[string]string{"config/a.yaml": "1"},
		Tables: map[string]*Table{
			"ade_tasks":    {DB: "kira.db", Rows: map[string]Row{"t1": {"id": "t1", "title": "Sample"}, "t2": {"id": "t2", "title": "Other"}}},
			"ade_sessions": {DB: "kira.db", Rows: map[string]Row{"s1": {"id": "s1", "state": "stopped"}}},
		},
	}
}

func TestCompare(t *testing.T) {
	cases := map[string]struct {
		change func(*State)
		want   []string
	}{
		"equal":                 {func(*State) {}, nil},
		"moved to another file": {func(s *State) { s.Tables["ade_tasks"].DB = "data.db" }, nil},
		"lost row":              {func(s *State) { delete(s.Tables["ade_tasks"].Rows, "t2") }, []string{"lost row ade_tasks [t2]"}},
		"doubled row": {func(s *State) { s.Tables["ade_tasks"].Rows["t1#2"] = Row{"id": "t1", "title": "Sample"} },
			[]string{"added row ade_tasks [t1#2]"}},
		"changed value": {func(s *State) { s.Tables["ade_tasks"].Rows["t1"]["title"] = "New" },
			[]string{`changed ade_tasks [t1].title: "Sample" -> "New"`}},
		"new column": {func(s *State) { s.Tables["ade_sessions"].Rows["s1"]["extra"] = "0" },
			[]string{`changed ade_sessions [s1].extra: "" -> "0"`}},
		"unknown table": {func(s *State) { s.Tables["surprise"] = &Table{DB: "kira.db", Rows: map[string]Row{}} },
			[]string{"unknown table surprise"}},
		"table in two files": {func(s *State) { s.Doubled = []string{"ade_tasks"} }, []string{"table in two files ade_tasks"}},
		"lost table":         {func(s *State) { delete(s.Tables, "ade_sessions") }, []string{"lost table ade_sessions"}},
		"changed file":       {func(s *State) { s.Files["config/a.yaml"] = "2" }, []string{"changed file config/a.yaml"}},
		// A start stops running sessions only: a stopped one that starts running is not allowed.
		"wrong start condition": {func(s *State) { s.Tables["ade_sessions"].Rows["s1"]["state"] = "running" },
			[]string{`changed ade_sessions [s1].state: "stopped" -> "running"`}},
	}
	for name, c := range cases {
		t.Run(name, func(t *testing.T) {
			after := sample()
			c.change(after)
			var got []string
			for _, d := range Compare(sample(), after).Differences {
				got = append(got, d.String())
			}
			if !slices.Equal(got, c.want) {
				t.Errorf("got %q, want %q", got, c.want)
			}
		})
	}
}

func TestUpgradeMustReachTheNewestStep(t *testing.T) {
	at := func(kira, review int) *State {
		versions := map[string]int{"kira.db": kira, "review.db": review}
		if kira >= dataStep {
			versions["data.db"] = dataVersion
		}
		return &State{Versions: versions, Tables: map[string]*Table{}}
	}
	newest := Latest()
	for name, c := range map[string]struct {
		after *State
		want  int
	}{
		"never ran":            {at(140, 8), 1},
		"stopped early":        {at(newest["kira.db"]-2, 8), 1},
		"review.db not opened": {at(newest["kira.db"], 8), 0},
		"all newest":           {at(newest["kira.db"], newest["review.db"]), 0},
	} {
		for how, report := range map[string]Report{"upgraded": Upgraded(at(140, 8), c.after), "started": Compare(at(140, 8), c.after)} {
			if len(report.Differences) != c.want {
				t.Errorf("%s, %s: %d differences, want %d:\n%s", name, how, len(report.Differences), c.want, report.Lines())
			}
		}
	}
}

// home writes a kira.db holding one row of the values and reads it.
func home(t *testing.T, doc, null, number any) *State {
	t.Helper()
	space := t.TempDir()
	db, err := sqlitex.Open(filepath.Join(space, "kira.db"))
	if err != nil {
		t.Fatal(err)
	}
	for _, q := range []string{
		`CREATE TABLE schema_version (version INTEGER)`, `INSERT INTO schema_version VALUES (156)`,
		`CREATE TABLE notes (id TEXT PRIMARY KEY, doc, maybe, num)`,
	} {
		if _, err := db.Exec(q); err != nil {
			t.Fatal(err)
		}
	}
	if _, err := db.Exec(`INSERT INTO notes VALUES ('n1', ?, ?, ?)`, doc, null, number); err != nil {
		t.Fatal(err)
	}
	if err := db.Close(); err != nil {
		t.Fatal(err)
	}
	s, err := Read(space)
	if err != nil {
		t.Fatal(err)
	}
	return s
}

func TestCompareKeepsTextAndType(t *testing.T) {
	const doc = `{ "b":1, "a":2, "a":3 }`
	old := home(t, doc, nil, 7)
	for name, after := range map[string]*State{
		"JSON written again":  home(t, `{"a":3,"b":1}`, nil, 7),
		"null became text":    home(t, doc, "NULL", 7),
		"integer became text": home(t, doc, nil, "7"),
		"integer became real": home(t, doc, nil, 7.0),
	} {
		if got := Upgraded(old, after).Differences; len(got) != 1 {
			t.Errorf("%s: differences %v, want one", name, got)
		}
	}
}

func TestPrivate(t *testing.T) {
	clean := []byte(Placeholder + "/home/.profile and https://api.example.test/things")
	if got := Private("a", clean, "vm"); got != nil {
		t.Errorf("a clean file: %v", got)
	}
	for _, s := range []string{"/home/someone/x", "/Users/someone", "/root/go", "on vm now"} {
		if Private("a", []byte(s), "vm") == nil {
			t.Errorf("%q passes", s)
		}
	}
}

// A split table is whole only with the rows of both files, and no row may be in both.
func TestReadJoinsSplitTables(t *testing.T) {
	space := t.TempDir()
	for file, rows := range map[string]string{"kira.db": `('a', 'k1'), ('b', 'twice')`, "data.db": `('c', 'k2'), ('b', 'twice')`} {
		db, err := sqlitex.Open(filepath.Join(space, file))
		if err != nil {
			t.Fatal(err)
		}
		for _, q := range []string{
			`CREATE TABLE secret_values (scope TEXT, name TEXT, PRIMARY KEY (scope, name))`,
			`INSERT INTO secret_values VALUES ` + rows,
			`CREATE TABLE notes (id TEXT PRIMARY KEY)`,
		} {
			if _, err := db.Exec(q); err != nil {
				t.Fatal(err)
			}
		}
		if err := db.Close(); err != nil {
			t.Fatal(err)
		}
	}
	s, err := Read(space)
	if err != nil {
		t.Fatal(err)
	}
	got := slices.Sorted(maps.Keys(s.Tables["secret_values"].Rows))
	if want := []string{"a|k1", "b|twice", "b|twice in data.db too", "c|k2"}; !slices.Equal(got, want) {
		t.Errorf("rows %q, want %q", got, want)
	}
	if !slices.Equal(s.Doubled, []string{"notes"}) {
		t.Errorf("doubled %q, want notes", s.Doubled)
	}
}
