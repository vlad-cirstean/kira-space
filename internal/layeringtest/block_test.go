package layeringtest_test

import (
	"os"
	"path"
	"path/filepath"
	"slices"
	"testing"

	"github.com/kirathecat/kira-studio/internal/layeringtest"
)

var fixture = layeringtest.BlockRules{
	Root:        "testdata/block",
	Module:      "example/",
	Dirs:        []string{"."},
	Ignore:      func(string) bool { return false },
	InBlock:     func(file string) bool { return path.Dir(file) == "block" || file == "bridge/inside.go" },
	Allowed:     func(dir string) bool { return dir == "block" || dir == "help" || dir == "doors" },
	Helper:      func(dir string) bool { return dir == "help" },
	Mixed:       func(dir string) bool { return dir == "bridge" },
	Tables:      map[string]string{"Own": "own", "Theirs": "theirs", "Both": "both"},
	BlockTables: []string{"own"},
	SplitTables: []string{"both"},
	RustDir:     "rust",
}

// A mixed folder names its files, a helper imports only helpers, and a table counts in a string
// literal as much as through its Go name.
func TestViolations(t *testing.T) {
	got, err := layeringtest.Violations(fixture)
	if err != nil {
		t.Fatal(err)
	}
	want := []string{
		"block -> core", "block/block.go -> theirs", "bridge/inside.go -> core", "bridge/outside.go -> own",
		"help -> block", "rust/core.rs -> own",
	}
	if !slices.Equal(got, want) {
		t.Errorf("violations = %q, want %q", got, want)
	}
}

// usesFixture is a module of its own, written out for the test: a go.mod in the tree would count
// as one of the repo's modules.
var usesFixture = map[string]string{
	"go.mod":          "module example\n\ngo 1.27\n",
	"mixed/core.go":   "package mixed\n\ntype Repo struct{ Name string }\n\nfunc (Repo) Get() string { return \"\" }\n\nfunc helper() {}\n",
	"mixed/inside.go": "package mixed\n\ntype Holder struct{ Repo Repo }\n\nfunc New() Holder {\n\thelper()\n\treturn Holder{}\n}\n",
	// The core's type is never named here.
	"block/block.go": "package block\n\nimport \"example/mixed\"\n\nfunc read() string {\n\th := mixed.New()\n\treturn h.Repo.Get() + h.Repo.Name\n}\n\nvar _ = read\n",
}

// What a mixed folder declares outside the block is found however a block file reaches it.
func TestViolationsByUse(t *testing.T) {
	root := t.TempDir()
	for name, body := range usesFixture {
		file := filepath.Join(root, name)
		if err := os.MkdirAll(filepath.Dir(file), 0o755); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(file, []byte(body), 0o644); err != nil {
			t.Fatal(err)
		}
	}
	got, err := layeringtest.Violations(layeringtest.BlockRules{
		Root:    root,
		Module:  "example/",
		Dirs:    []string{"."},
		Ignore:  func(string) bool { return false },
		InBlock: func(file string) bool { return path.Dir(file) == "block" || file == "mixed/inside.go" },
		Allowed: func(string) bool { return true },
		Helper:  func(string) bool { return false },
		Mixed:   func(dir string) bool { return dir == "mixed" },
		Typed:   true,
	})
	if err != nil {
		t.Fatal(err)
	}
	want := []string{
		"block -> mixed/core.go#Get", "block -> mixed/core.go#Name",
		"mixed/inside.go -> mixed/core.go#Repo", "mixed/inside.go -> mixed/core.go#helper",
	}
	if !slices.Equal(got, want) {
		t.Errorf("violations = %q, want %q", got, want)
	}
}

func TestCompare(t *testing.T) {
	added, stale, err := layeringtest.Compare([]string{"a -> b", "c -> d"}, "# kept\na -> b: P1\ne -> f: P1\n")
	if err != nil {
		t.Fatal(err)
	}
	if !slices.Equal(added, []string{"c -> d"}) || !slices.Equal(stale, []string{"e -> f"}) {
		t.Errorf("added %q, stale %q", added, stale)
	}
	if _, _, err := layeringtest.Compare(nil, "a -> b\n"); err == nil {
		t.Error("a line without a phase passed")
	}
}
