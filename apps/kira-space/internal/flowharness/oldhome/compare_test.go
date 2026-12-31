package oldhome

import (
	"path/filepath"
	"regexp"
	"slices"
	"strconv"
	"testing"
)

// The one path to move with the .sql files.
var migrationDirs = map[string]string{
	"kira.db":   "apps/kira-space/internal/storage/migrations",
	"review.db": "apps/kira-space/internal/gitreview/migrations",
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
		Versions: map[string]int{"kira.db": 155},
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
