// Package layeringtest holds the dependency checks: no internal/* package of a module, except an
// exempt set, depends on internal/bridge (the IPC transport layer), and a package that must stay
// free of the app depends only on what it names. Block guards a part of a module that must be able
// to leave it.
package layeringtest

import (
	"errors"
	"os/exec"
	"slices"
	"strings"
	"testing"
)

// RunAllowing asserts no internal/* package under modulePrefix, except exempt ones, depends on
// internal/bridge, apart from bridge subpackages (a dependency-path suffix such as
// "/internal/bridge/adewire") domain packages may import: wire-type leaves. modulePrefix is fully
// qualified, never "./internal/..." (`go test` runs inside internal/).
func RunAllowing(t *testing.T, modulePrefix string, exempt map[string]bool, allowedDeps []string) {
	t.Helper()
	pkgs := goList(t, modulePrefix+"internal/...")
	if len(pkgs) < 10 {
		t.Fatalf("go list ./internal/... returned only %d packages, expected far more: %v", len(pkgs), pkgs)
	}
	checked := 0
	for _, pkg := range pkgs {
		short := strings.TrimPrefix(pkg, modulePrefix)
		if exempt[short] {
			continue
		}
		checked++
		t.Run(short, func(t *testing.T) {
			for _, dep := range goList(t, "-deps", pkg) {
				if strings.Contains(dep, "/internal/bridge") && !slices.ContainsFunc(allowedDeps, func(a string) bool { return strings.HasSuffix(dep, a) }) {
					t.Fatalf("%s depends on %s — a domain package must not import the IPC transport layer (internal/bridge)", pkg, dep)
				}
			}
		})
	}
	if checked == 0 {
		t.Fatal("no non-exempt internal/* packages were checked — the exemption set has likely grown to swallow everything")
	}
}

// RunOnly asserts that every dependency of pkg under modulePrefix, pkg itself apart, is in allowed.
// Entries are package patterns relative to modulePrefix, as `go list` reads them. An empty list
// allows none.
func RunOnly(t *testing.T, modulePrefix, pkg string, allowed []string) {
	t.Helper()
	patterns := make([]string, len(allowed))
	for i, a := range allowed {
		patterns[i] = modulePrefix + a
	}
	var named []string
	// `go list` without a pattern lists the current folder.
	if len(patterns) > 0 {
		named = goList(t, patterns...)
	}
	checked := 0
	for _, dep := range goList(t, "-deps", modulePrefix+pkg) {
		short, ours := strings.CutPrefix(dep, modulePrefix)
		if !ours || short == pkg {
			continue
		}
		checked++
		if !slices.Contains(named, dep) {
			t.Errorf("%s depends on %s, which is not in its allowed list", pkg, short)
		}
	}
	if checked == 0 && len(allowed) > 0 {
		t.Fatalf("go list -deps %s listed no dependency of this module", pkg)
	}
}

// goList returns the packages `go list` prints for args.
func goList(t *testing.T, args ...string) []string {
	t.Helper()
	out, err := exec.Command("go", append([]string{"list"}, args...)...).Output()
	if err != nil {
		var exit *exec.ExitError
		if errors.As(err, &exit) {
			t.Fatalf("go list %v: %v\n%s", args, err, exit.Stderr)
		}
		t.Fatalf("go list %v: %v", args, err)
	}
	return strings.Fields(string(out))
}
