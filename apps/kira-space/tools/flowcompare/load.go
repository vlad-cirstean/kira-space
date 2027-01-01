package main

import (
	"errors"
	"io/fs"
	"os"
	"path"
	"path/filepath"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/tools/internal/gittree"
	"github.com/kirathecat/kira-studio/apps/kira-space/tools/internal/toolout"
)

const (
	flowsDir    = "apps/kira-space/internal/flows"
	contractDir = "apps/kira-space/tests/contract"
	// sharedHelpers holds the checking helpers that flow packages share.
	sharedHelpers = "apps/kira-space/internal/flowharness/wireapp/shared.go"
)

// sources are the flow test files by path below flowsDir, so "package/file_test.go".
type sources map[string][]byte

func git(root string, args ...string) ([]byte, error) { return toolout.Read(root, nil, "git", args...) }

// baseSources reads the flow tests of a commit.
func baseSources(root, base string) (sources, error) {
	s := sources{}
	err := gittree.Each(root, base, func(path string, _ fs.FileMode, b []byte) error {
		if name, ok := strings.CutPrefix(path, flowsDir+"/"); ok && strings.HasSuffix(name, "_test.go") {
			s[name] = b
		}
		return nil
	}, flowsDir)
	if err != nil {
		return nil, err
	}
	return s, nil
}

// treeSources reads the flow tests below dir.
func treeSources(dir string) (sources, error) {
	s := sources{}
	err := filepath.WalkDir(dir, func(p string, d fs.DirEntry, err error) error {
		if err != nil || d.IsDir() || !strings.HasSuffix(p, "_test.go") {
			return err
		}
		rel, err := filepath.Rel(dir, p)
		if err != nil {
			return err
		}
		s[filepath.ToSlash(rel)], err = os.ReadFile(p)
		return err
	})
	return s, err
}

func (s sources) byPackage() map[string]sources {
	out := map[string]sources{}
	for name, b := range s {
		pkg := path.Dir(name)
		if out[pkg] == nil {
			out[pkg] = sources{}
		}
		out[pkg][name] = b
	}
	return out
}

// baseHelpers reads the shared helpers of a commit, nil where it has none.
func baseHelpers(root, base string) ([]byte, error) {
	found, err := git(root, "ls-tree", "--name-only", base, "--", sharedHelpers)
	if err != nil || len(found) == 0 {
		return nil, err
	}
	return git(root, "show", base+":"+sharedHelpers)
}

func treeHelpers(root string) ([]byte, error) {
	b, err := os.ReadFile(filepath.Join(root, sharedHelpers))
	if errors.Is(err, fs.ErrNotExist) {
		return nil, nil
	}
	return b, err
}

// changedContracts lists the recorded contract files that differ from base, new ones included.
func changedContracts(root, base string) ([]string, error) {
	changed, err := git(root, "diff", "--name-only", "--no-renames", base, "--", contractDir)
	if err != nil {
		return nil, err
	}
	added, err := git(root, "ls-files", "--others", "--exclude-standard", "--", contractDir)
	if err != nil {
		return nil, err
	}
	var out []string
	for _, p := range strings.Fields(string(changed) + string(added)) {
		out = append(out, "contract/"+path.Base(p))
	}
	return out, nil
}
