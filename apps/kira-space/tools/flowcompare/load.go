package main

import (
	"archive/tar"
	"bytes"
	"errors"
	"io"
	"io/fs"
	"os"
	"os/exec"
	"path"
	"path/filepath"
	"strings"
)

const (
	flowsDir    = "apps/kira-space/internal/flows"
	contractDir = "apps/kira-space/tests/contract"
)

// sources are the flow test files by path below flowsDir, so "package/file_test.go".
type sources map[string][]byte

func git(root string, args ...string) ([]byte, error) {
	cmd := exec.Command("git", args...)
	cmd.Dir = root
	var stderr bytes.Buffer
	cmd.Stderr = &stderr
	out, err := cmd.Output()
	if err != nil {
		return nil, errors.New("git " + strings.Join(args, " ") + ": " + strings.TrimSpace(stderr.String()))
	}
	return out, nil
}

// baseSources reads the flow tests of a commit.
func baseSources(root, base string) (sources, error) {
	out, err := git(root, "archive", base, "--", flowsDir)
	if err != nil {
		return nil, err
	}
	s := sources{}
	for r := tar.NewReader(bytes.NewReader(out)); ; {
		h, err := r.Next()
		if errors.Is(err, io.EOF) {
			return s, nil
		}
		if err != nil {
			return nil, err
		}
		name, ok := strings.CutPrefix(h.Name, flowsDir+"/")
		if !ok || h.Typeflag != tar.TypeReg || !strings.HasSuffix(name, "_test.go") {
			continue
		}
		b, err := io.ReadAll(r)
		if err != nil {
			return nil, err
		}
		s[name] = b
	}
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
