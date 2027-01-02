package main

import (
	"io"
	"maps"
	"path"
	"path/filepath"
	"regexp"
	"slices"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/tools/internal/gotests"
	"github.com/kirathecat/kira-studio/apps/kira-space/tools/internal/toolout"
)

// pendingReason is the phase that ports what is missing, then what that is.
var pendingReason = regexp.MustCompile(`^P\d+ \S`)

// checkPending compares a run on the Rust backend with the listed tests that do not pass there yet,
// for the packages that ran. declared holds every test of those packages, refSkips the ones that
// skip on the reference backend as well.
func (r testRun) checkPending(listed map[string]string, declared, refSkips map[string]bool) findings {
	out := findings{}
	for key, result := range r.results {
		switch {
		case result == failed:
			if listed[key] == "" {
				out.add(key, "fails and is not listed")
			}
		case result == passed && listed[key] != "":
			out.add(key, "listed as pending, but passes")
		case result == skipped && !refSkips[key]:
			out.add(key, "skips here and not on the reference backend")
		}
	}
	for _, pkg := range r.unexplained() {
		out.add(pkg, "the package failed with no failing test")
	}
	for key := range declared {
		if r.results[key] == "" && listed[key] == "" {
			out.add(key, "did not finish and is not listed")
		}
	}
	for key, reason := range listed {
		if !pendingReason.MatchString(reason) {
			out.add(key, "the reason names no phase: want `Pnn what is missing`")
		}
		pkg, _, _ := strings.Cut(key, ".")
		if r.ran[pkg] && !declared[key] {
			out.add(key, "listed, but there is no such test")
		}
	}
	return out
}

// unexplained lists the packages that failed with no failing test: one that broke off.
func (r testRun) unexplained() []string {
	broken := maps.Clone(r.broken)
	for key, result := range r.results {
		if result == failed {
			pkg, _, _ := strings.Cut(key, ".")
			delete(broken, pkg)
		}
	}
	return slices.Collect(maps.Keys(broken))
}

// declaredTests names every test of the packages as "package.Test".
func declaredTests(root string, packages []string) (map[string]bool, error) {
	const format = `{{range .TestGoFiles}}{{$.Dir}}/{{.}}{{"\n"}}{{end}}` +
		`{{range .XTestGoFiles}}{{$.Dir}}/{{.}}{{"\n"}}{{end}}`
	files, err := toolout.Read(root, nil, "go", append([]string{"list", "-f", format}, packages...)...)
	if err != nil {
		return nil, err
	}
	out := map[string]bool{}
	for file := range strings.Lines(string(files)) {
		file = strings.TrimSpace(file)
		if file == "" {
			continue
		}
		names, err := gotests.Names(file)
		if err != nil {
			return nil, err
		}
		for _, name := range names {
			out[path.Base(filepath.ToSlash(filepath.Dir(file)))+"."+name] = true
		}
	}
	return out, nil
}

// skipsOnReference runs the tests that skipped once more on the reference backend and returns those
// that skip
// there too.
func skipsOnReference(root string, run testRun, packages []string, log io.Writer) (map[string]bool, error) {
	names := map[string][]string{} // package name to its skipped tests
	for key, result := range run.results {
		if result == skipped {
			pkg, name, _ := strings.Cut(key, ".")
			names[pkg] = append(names[pkg], regexp.QuoteMeta(name))
		}
	}
	out := map[string]bool{}
	if len(names) == 0 {
		return out, nil
	}
	wanted, err := toolout.Read(root, nil, "go", append([]string{"list"}, packages...)...)
	if err != nil {
		return nil, err
	}
	for _, p := range strings.Fields(string(wanted)) {
		tests := names[path.Base(p)]
		if len(tests) == 0 {
			continue
		}
		slices.Sort(tests)
		again, err := runTests(root, "reference", []string{p}, []string{"-run", "^(" + strings.Join(tests, "|") + ")$"}, log)
		if err != nil {
			return nil, err
		}
		for key, result := range again.results {
			if result == skipped {
				out[key] = true
			}
		}
	}
	return out, nil
}
