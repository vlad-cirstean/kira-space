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
	Shared:      func(file string) bool { return file == "bridge/shared.go" },
	BlockDir:    func(dir string) bool { return dir == "block" },
	Composes:    func(file, _ string) bool { return file == "app/app.go" },
}

// A mixed folder names its files, a helper or shared file imports only helpers, only a composing
// file outside the block imports it, and a table counts in a string literal as much as through its
// Go name.
func TestViolations(t *testing.T) {
	got, err := layeringtest.Violations(fixture)
	if err != nil {
		t.Fatal(err)
	}
	want := []string{
		"block -> core", "block/block.go -> theirs", "bridge/inside.go -> core", "bridge/outside.go -> block",
		"bridge/outside.go -> own", "bridge/shared.go -> core", "help -> block", "rust/core.rs -> own",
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
	// Reaches a block declaration of its own folder.
	"mixed/reach.go": "package mixed\n\nvar _ = New\n",
	// The core's type is never named here.
	"block/block.go": "package block\n\nimport \"example/mixed\"\n\nfunc read() string {\n\th := mixed.New()\n\treturn h.Repo.Get() + h.Repo.Name\n}\n\nvar _ = read\n",
}

func writeModule(t *testing.T, files map[string]string) string {
	t.Helper()
	root := t.TempDir()
	for name, body := range files {
		file := filepath.Join(root, name)
		if err := os.MkdirAll(filepath.Dir(file), 0o755); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(file, []byte(body), 0o644); err != nil {
			t.Fatal(err)
		}
	}
	return root
}

// What a mixed folder declares on one side is found however the other side reaches it.
func TestViolationsByUse(t *testing.T) {
	root := writeModule(t, usesFixture)
	got, err := layeringtest.Violations(layeringtest.BlockRules{
		Root:     root,
		Module:   "example/",
		Dirs:     []string{"."},
		Ignore:   func(string) bool { return false },
		InBlock:  func(file string) bool { return path.Dir(file) == "block" || file == "mixed/inside.go" },
		Allowed:  func(string) bool { return true },
		Helper:   func(string) bool { return false },
		Mixed:    func(dir string) bool { return dir == "mixed" },
		Typed:    true,
		BlockDir: func(dir string) bool { return dir == "block" },
	})
	if err != nil {
		t.Fatal(err)
	}
	want := []string{
		"block -> mixed/core.go#Get", "block -> mixed/core.go#Name",
		"mixed/inside.go -> mixed/core.go#Repo", "mixed/inside.go -> mixed/core.go#helper",
		"mixed/reach.go -> mixed/inside.go#New",
	}
	if !slices.Equal(got, want) {
		t.Errorf("violations = %q, want %q", got, want)
	}
}

// exception is a module where two files outside the block name its types.
var exceptionFixture = map[string]string{
	"go.mod":         "module example\n\ngo 1.27\n",
	"block/block.go": "package block\n\ntype Rule struct{}\n\nconst Max = 1\n\nfunc Check(Rule) {}\n",
	"core/types.go":  "package core\n\nimport \"example/block\"\n\nvar rules [block.Max]block.Rule\n\nvar _ = rules\n",
	"core/calls.go":  "package core\n\nimport \"example/block\"\n\nfunc run() { block.Check(block.Rule{}) }\n\nvar _ = run\n",
	"core/other.go":  "package core\n\nimport \"example/block\"\n\nvar _ block.Rule\n",
}

// A naming file uses the block's types and constants, never its functions.
func TestViolationsOfNaming(t *testing.T) {
	root := writeModule(t, exceptionFixture)
	got, err := layeringtest.Violations(layeringtest.BlockRules{
		Root:     root,
		Module:   "example/",
		Dirs:     []string{"."},
		Ignore:   func(string) bool { return false },
		InBlock:  func(file string) bool { return path.Dir(file) == "block" },
		Allowed:  func(string) bool { return true },
		Helper:   func(string) bool { return false },
		Mixed:    func(string) bool { return false },
		Typed:    true,
		BlockDir: func(dir string) bool { return dir == "block" },
		Names:    func(file, _ string) bool { return file != "core/other.go" },
	})
	if err != nil {
		t.Fatal(err)
	}
	// A subject outside a mixed folder is its folder, so both calls and the unlisted file read
	// "core".
	want := []string{"core -> block", "core -> block/block.go#Check", "core -> block/block.go#Rule"}
	if !slices.Equal(got, want) {
		t.Errorf("violations = %q, want %q", got, want)
	}
}
