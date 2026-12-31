package main

import (
	"bytes"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"os"
	"path/filepath"
	"slices"
	"sort"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/tools/coremap/areas"
	"github.com/kirathecat/kira-studio/apps/kira-space/tools/internal/gotests"
	"github.com/kirathecat/kira-studio/apps/kira-space/tools/internal/toolout"
)

// listPackage is the part of `go list -json` the counts need.
type listPackage struct {
	Dir, ImportPath                                                       string
	GoFiles, CgoFiles, IgnoredGoFiles, TestGoFiles, XTestGoFiles, Imports []string
}

func moduleRoot() (string, error) {
	out, err := toolout.Read("", nil, "go", "env", "GOMOD")
	if err != nil {
		return "", err
	}
	mod := strings.TrimSpace(string(out))
	if mod == "" || mod == os.DevNull {
		return "", errors.New("not inside the module")
	}
	return filepath.Dir(mod), nil
}

func listPackages(root string) ([]listPackage, error) {
	out, err := toolout.Read(root, nil, "go", "list", "-json", "./...")
	if err != nil {
		return nil, err
	}
	var pkgs []listPackage
	for dec := json.NewDecoder(bytes.NewReader(out)); ; {
		var p listPackage
		if err := dec.Decode(&p); errors.Is(err, io.EOF) {
			return pkgs, nil
		} else if err != nil {
			return nil, err
		}
		pkgs = append(pkgs, p)
	}
}

// sources are the non-test files, those of other platforms included.
func (p listPackage) sources() []string {
	all := slices.Concat(p.GoFiles, p.CgoFiles, p.IgnoredGoFiles)
	return slices.DeleteFunc(all, func(f string) bool { return strings.HasSuffix(f, "_test.go") })
}

func (p listPackage) testFiles() []string {
	out := slices.Concat(p.TestGoFiles, p.XTestGoFiles)
	for _, f := range p.IgnoredGoFiles {
		if strings.HasSuffix(f, "_test.go") {
			out = append(out, f)
		}
	}
	return out
}

func countLines(file string) (int, error) {
	b, err := os.ReadFile(file)
	if err != nil {
		return 0, err
	}
	n := bytes.Count(b, []byte("\n"))
	if len(b) > 0 && b[len(b)-1] != '\n' {
		n++
	}
	return n, nil
}

func relTo(root, p string) string { return filepath.ToSlash(strings.TrimPrefix(p, root+"/")) }

// lineCounts gives the lines of code per area, file by file, and the packages with no area.
func lineCounts(root string, areaOf *areas.Map, pkgs []listPackage) (map[string]int, error) {
	out := map[string]int{}
	var unmapped []string
	for _, p := range pkgs {
		if areaOf.Pkg(p.ImportPath) == "" {
			unmapped = append(unmapped, p.ImportPath)
			continue
		}
		for _, f := range p.sources() {
			n, err := countLines(filepath.Join(p.Dir, f))
			if err != nil {
				return nil, err
			}
			out[areaOf.File(relTo(root, filepath.Join(p.Dir, f)))] += n
		}
	}
	if len(unmapped) > 0 {
		sort.Strings(unmapped)
		return nil, fmt.Errorf("no area for (add to areaTable): %s", strings.Join(unmapped, ", "))
	}
	return out, nil
}

// unitTest is one test function outside the flow tests; TestMain is no test.
type unitTest struct {
	Package, Name, Area string // Package is its folder, relative to the module
}

func unitTestList(root string, areaOf *areas.Map, pkgs []listPackage) ([]unitTest, error) {
	var out []unitTest
	for _, p := range pkgs {
		if strings.Contains(p.ImportPath, "/internal/flows/") {
			continue
		}
		for _, f := range p.testFiles() {
			file := filepath.Join(p.Dir, f)
			names, err := gotests.Names(file)
			if err != nil {
				return nil, err
			}
			// repos and bridge tests take the area of the file they test.
			area := areaOf.File(strings.TrimSuffix(relTo(root, file), "_test.go") + ".go")
			for _, name := range names {
				out = append(out, unitTest{Package: relTo(root, p.Dir), Name: name, Area: area})
			}
		}
	}
	return out, nil
}

// unitTests counts the test functions per area; flow tests have their own report.
func unitTests(root string, areaOf *areas.Map, pkgs []listPackage) (map[string]int, error) {
	list, err := unitTestList(root, areaOf, pkgs)
	out := map[string]int{}
	for _, t := range list {
		out[t.Area]++
	}
	return out, err
}

// allowedLines counts the lines of the helper list.
func allowedLines(pkgs []listPackage) (int, error) {
	total := 0
	for _, p := range pkgs {
		if areas.Helpers[strings.TrimPrefix(p.ImportPath, areas.ModulePath)] == "" {
			continue
		}
		for _, f := range p.sources() {
			n, err := countLines(filepath.Join(p.Dir, f))
			if err != nil {
				return 0, err
			}
			total += n
		}
	}
	return total, nil
}

// helper is a package outside the block that the block imports, directly or not.
type helper struct {
	Package, Area string
	Lines         int
}

func blockHelpers(areaOf *areas.Map, pkgs []listPackage) ([]helper, error) {
	byPath := map[string]listPackage{}
	for _, p := range pkgs {
		byPath[p.ImportPath] = p
	}
	// The bridge and the repos hold one file per area, so their imports are not the block's.
	skip := map[string]bool{areas.ModulePath + areas.AppPrefix + "bridge": true, areas.ModulePath + areas.AppPrefix + "storage/repos": true}
	seen := map[string]bool{}
	var todo []string
	for _, p := range pkgs {
		if slices.Contains(areas.BlockAreas, areaOf.Pkg(p.ImportPath)) && !strings.Contains(p.ImportPath, "testsupport") && !strings.Contains(p.ImportPath, "apifilestest") {
			seen[p.ImportPath] = true
			todo = append(todo, p.ImportPath)
		}
	}
	for len(todo) > 0 {
		p := byPath[todo[len(todo)-1]]
		todo = todo[:len(todo)-1]
		for _, q := range p.Imports {
			if _, mine := byPath[q]; mine && !seen[q] && !skip[q] {
				seen[q] = true
				todo = append(todo, q)
			}
		}
	}
	var out []helper
	for path := range seen {
		area := areaOf.Pkg(path)
		if slices.Contains(areas.BlockAreas, area) {
			continue
		}
		h := helper{Package: strings.TrimPrefix(path, areas.ModulePath), Area: area}
		for _, f := range byPath[path].sources() {
			n, err := countLines(filepath.Join(byPath[path].Dir, f))
			if err != nil {
				return nil, err
			}
			h.Lines += n
		}
		out = append(out, h)
	}
	sort.Slice(out, func(i, j int) bool { return out[i].Package < out[j].Package })
	return out, nil
}
