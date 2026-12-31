// Package layeringtest holds the dependency checks: no internal/* package of a module, except an
// exempt set, depends on internal/bridge (the IPC transport layer), and a package that must stay
// free of the app depends only on what it names.
package layeringtest

import (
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
	listOut, err := exec.Command("go", "list", modulePrefix+"internal/...").CombinedOutput()
	if err != nil {
		t.Fatalf("go list %sinternal/...: %v\n%s", modulePrefix, err, listOut)
	}
	pkgs := strings.Fields(string(listOut))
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
			out, err := exec.Command("go", "list", "-deps", pkg).CombinedOutput()
			if err != nil {
				t.Fatalf("go list -deps %s: %v\n%s", pkg, err, out)
			}
			for _, dep := range strings.Fields(string(out)) {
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
// Entries are relative to modulePrefix; one ending in "/..." allows the whole tree.
func RunOnly(t *testing.T, modulePrefix, pkg string, allowed []string) {
	t.Helper()
	out, err := exec.Command("go", "list", "-deps", modulePrefix+pkg).CombinedOutput()
	if err != nil {
		t.Fatalf("go list -deps %s: %v\n%s", pkg, err, out)
	}
	checked := 0
	for _, dep := range strings.Fields(string(out)) {
		short, ours := strings.CutPrefix(dep, modulePrefix)
		if !ours || short == pkg {
			continue
		}
		checked++
		if !slices.ContainsFunc(allowed, func(a string) bool {
			tree, whole := strings.CutSuffix(a, "/...")
			return short == a || whole && (short == tree || strings.HasPrefix(short, tree+"/"))
		}) {
			t.Errorf("%s depends on %s, which is not in its allowed list", pkg, short)
		}
	}
	if checked == 0 {
		t.Fatalf("go list -deps %s listed no dependency of this module", pkg)
	}
}
