package main

import (
	"os"
	"path/filepath"
	"slices"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/tools/coremap/areas"
)

func TestLedgerCheck(t *testing.T) {
	file := filepath.Join(t.TempDir(), "git.txt")
	body := `# comment
a.TestCovered: P1028 covered gitflow.TestX
a.TestCoveredGone: P1028 covered gitflow.TestNone
a.TestDroppedAndGone: P1022 drop deleted seam
a.TestKeptGone: P1028 keep helper
a.TestPortGone: P1028 port
a.TestPortedMissing: P1028 ported kira-git nothing
a.TestPresent: P1028 port
a.TestPresent: P1029 port
a.TestNoReason: P1028 drop
a.TestWord: P1028 skip
deleted.TestPortGone: P1028 port
a/testdata: P1028
`
	if err := os.WriteFile(file, []byte(body), 0o644); err != nil {
		t.Fatal(err)
	}
	rows, problems, err := parseLedger(file)
	if err != nil {
		t.Fatal(err)
	}
	found, err := checkLedger(rows, ledgerTree{
		tests:    map[string]string{"a.TestPresent": "git", "a.TestMissing": "git", "a.TestWord": "ade", "a.TestNoReason": "git"},
		testdata: map[string]string{"b/testdata": "git"},
		flows:    map[string]bool{"gitflow.TestX": true},
		hasGo:    func(folder, _ string) bool { return folder == "a" },
		stays:    func(pkg string) bool { return pkg == "deleted" },
		rustTest: func(string, string) (bool, error) { return false, nil },
	})
	if err != nil {
		t.Fatal(err)
	}
	want := []string{
		"git.txt:9: a.TestPresent has two rows",
		"git.txt:10: a.TestNoReason is out of order",
		"git.txt: a.TestCoveredGone: no flow test \"gitflow.TestNone\"",
		"git.txt: a.TestKeptGone: a is not a package that stays",
		"git.txt: a.TestKeptGone: no such test",
		"git.txt: a.TestMissing: test has no row",
		"git.txt: a.TestNoReason: drop needs a reason",
		"git.txt: a.TestPortGone: no such test",
		"git.txt: a.TestPortedMissing: no Rust test nothing in crate kira-git",
		"git.txt: a.TestPresent: unknown phase \"P1029\"",
		"git.txt: a.TestWord: belongs in ade.txt",
		"git.txt: a.TestWord: unknown word \"skip\"",
		"git.txt: a/testdata: no such testdata folder",
		"git.txt: b/testdata: testdata folder has no row",
	}
	problems = append(problems, found...)
	if !slices.Equal(problems, want) {
		t.Errorf("got:\n%q\nwant:\n%q", problems, want)
	}
}

func TestRustTestFinder(t *testing.T) {
	dir := t.TempDir()
	for name, body := range map[string]string{
		"c/Cargo.toml": "[package]\nedition = \"2024\"\nname = \"demo\"\n",
		"c/src/lib.rs": "#[test]\n#[should_panic]\nfn real() {}\nfn helper() {}\n#[tokio::test]\nasync fn waits() {}\n" +
			"#[test]\n#[ignore]\nfn skipped() {}\n#[ignore = \"slow\"]\n// why\n#[test]\nfn skipped_first() {}\n#[test] #[ignore] fn inline() {}\n" +
			"#[cfg(test)]\nmod tests {\n    fn setup() {}\n}\n#[cfg(test)]\nfn only_built() {}\n    #[test] fn one_line() {}\n",
	} {
		p := filepath.Join(dir, name)
		if err := os.MkdirAll(filepath.Dir(p), 0o755); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(p, []byte(body), 0o644); err != nil {
			t.Fatal(err)
		}
	}
	find := rustTestFinder(dir)
	for name, want := range map[string]bool{
		"real": true, "waits": true, "one_line": true, "helper": false, "rea": false,
		"skipped": false, "skipped_first": false, "inline": false, "setup": false, "only_built": false,
	} {
		got, err := find("demo", name)
		if err != nil {
			t.Fatal(err)
		}
		if got != want {
			t.Errorf("%s: got %v, want %v", name, got, want)
		}
	}
}

// After the core's files of a mixed folder are deleted, the block's stay: an open row of a deleted
// test then stands, while one whose area still has code there is a wrong name.
func TestGoFinderInMixedFolders(t *testing.T) {
	root := t.TempDir()
	const repos = "apps/kira-space/internal/storage/repos"
	for _, name := range []string{"connections.go", "helpers.go", "adelogs_test.go"} {
		p := filepath.Join(root, repos, name)
		if err := os.MkdirAll(filepath.Dir(p), 0o755); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(p, []byte("package repos\n"), 0o644); err != nil {
			t.Fatal(err)
		}
	}
	has := goFinder(root, areas.New())
	for area, want := range map[string]bool{"ade": false, "files": false, "storage": true} {
		if got := has(repos, area); got != want {
			t.Errorf("%s: got %v, want %v", area, got, want)
		}
	}
}
