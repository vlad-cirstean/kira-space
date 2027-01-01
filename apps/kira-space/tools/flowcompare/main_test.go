package main

import (
	"maps"
	"os"
	"os/exec"
	"path/filepath"
	"slices"
	"strings"
	"testing"
)

// The fixture pair holds one loss per rule, and TestKept none.
func TestCompareFindsEveryLoss(t *testing.T) {
	found, err := compare(fixture(t, "base"), fixture(t, "tree"), nil, nil)
	if err != nil {
		t.Fatal(err)
	}
	want := map[string]string{
		"pkg.TestGone":             "test is gone",
		"pkg.TestMessage":          `assertion gone: "n = %d, want one"`,
		"pkg.TestContract":         `contract value gone: "scen Service.Other"`,
		"pkg.TestSubtest":          `subtest gone: "second"`,
		"pkg.TestUnnamed":          "fewer unnamed checks",
		"pkg.TestHelperCall":       "fewer unnamed checks",
		"pkg.TestSkip":             "new skip",
		"pkg.TestCompleteFlowtest": "new skip",
		"pkg.TestCompleteHarness":  "new skip",
		"pkg.TestCompleteWire":     "new skip",
		"pkg.TestWait":             "a wait of 5s is longer now",
	}
	if got := slices.Sorted(maps.Keys(found)); !slices.Equal(got, slices.Sorted(maps.Keys(want))) {
		t.Fatalf("findings for %v: %v", got, found)
	}
	for key, text := range want {
		if !strings.Contains(strings.Join(found[key], "\n"), text) {
			t.Errorf("%s: got %q, want %q", key, found[key], text)
		}
	}

	left := excuse(found, map[string]string{"pkg.TestGone": "dropped", "pkg.TestKept": "nothing lost"})
	if left["pkg.TestGone"] != nil || left["pkg.TestKept"] == nil {
		t.Errorf("an exempt line must drop its finding, a stale one must be found: %v", left)
	}
}

func TestContractFilesMustNotChange(t *testing.T) {
	root := t.TempDir()
	run := func(args ...string) {
		cmd := exec.Command("git", append([]string{"-c", "user.name=a", "-c", "user.email=a@b", "-c", "commit.gpgsign=false"}, args...)...)
		cmd.Dir = root
		if out, err := cmd.CombinedOutput(); err != nil {
			t.Fatalf("git %v: %s", args, out)
		}
	}
	write := func(name, body string) {
		p := filepath.Join(root, contractDir, name)
		if err := os.MkdirAll(filepath.Dir(p), 0o755); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(p, []byte(body), 0o644); err != nil {
			t.Fatal(err)
		}
	}
	run("init", "-q")
	write("kept.json", "1")
	write("edited.json", "1")
	run("add", "-A")
	run("commit", "-qm", "base")
	write("edited.json", "2")
	write("new.json", "1")
	got, err := changedContracts(root, "HEAD")
	if err != nil {
		t.Fatal(err)
	}
	if want := []string{"contract/edited.json", "contract/new.json"}; !slices.Equal(got, want) {
		t.Fatalf("changed = %v, want %v", got, want)
	}
}

func fixture(t *testing.T, side string) sources {
	t.Helper()
	s, err := treeSources(filepath.Join("testdata", side))
	if err != nil {
		t.Fatal(err)
	}
	return s
}
