// Package layeringtest asserts no internal/* package of a module, except an exempt set, depends on
// internal/bridge, the IPC transport layer. Both apps' layering tests share it.
package layeringtest

import (
	"os/exec"
	"slices"
	"strings"
	"testing"
)

// Run asserts no internal/* package under modulePrefix depends on internal/bridge, except those in exempt
// (internal/-relative names). modulePrefix is fully qualified, never "./internal/..." (`go test` runs
// inside internal/).
func Run(t *testing.T, modulePrefix string, exempt map[string]bool) {
	t.Helper()
	RunAllowing(t, modulePrefix, exempt, nil)
}

// RunAllowing is Run plus bridge subpackages (a suffix of the dependency path, e.g.
// "/internal/bridge/adewire") domain packages may import: wire-type leaves with no transport imports.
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
