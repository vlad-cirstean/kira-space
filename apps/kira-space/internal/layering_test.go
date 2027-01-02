// layering_test.go guards the module-boundary rule: internal/bridge is the IPC transport layer, so
// no domain package below it imports it.
package internal_test

import (
	"os/exec"
	"slices"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/tools/coremap/areas"
	"github.com/kirathecat/kira-studio/internal/layeringtest"
)

const modulePrefix = "github.com/kirathecat/kira-studio/apps/kira-space/"

// The test packages that drive or read the bridge, and the block's own composition root.
var packagesExemptFromBridgeCheck = map[string]bool{
	"internal":                       true,
	"internal/bridge":                true,
	"internal/block":                 true,
	"internal/flowharness":           true,
	"internal/ipcfixture":            true,
	"internal/flowharness/fakeagent": true,
	"internal/flows/gitflow":         true,
	"internal/flows/repoflow":        true,
	"internal/flows/adeflow":         true,
	"internal/flows/termflow":        true,
	"internal/flows/appflow":         true,
	"internal/flows/mobileflow":      true,
}

// A domain package of the block does not import the IPC transport layer.
func TestDomainPackagesDoNotImportBridge(t *testing.T) {
	layeringtest.RunAllowing(t, modulePrefix, packagesExemptFromBridgeCheck, nil)
}

// unlisted returns the packages, relative to the module, that no list of areas names: Go that is
// neither the block, nor what it needs, nor test source.
func unlisted(pkgs []string) []string {
	of := areas.New()
	var out []string
	for _, pkg := range pkgs {
		area := of.Pkg(pkg)
		if !areas.IsBlock(area) && area != areas.Testing && !areas.Mixed(pkg) && !areas.Stays(pkg) && areas.WaitsP1027[pkg] == "" {
			out = append(out, pkg)
		}
	}
	return out
}

func TestEveryGoPackageIsListed(t *testing.T) {
	if got := unlisted([]string{"internal/seeded", "apps/kira-space/internal/door"}); !slices.Equal(got, []string{"internal/seeded"}) {
		t.Fatalf("unlisted = %v, want the seeded package only", got)
	}
	out, err := exec.Command("go", "list", "-e", areas.ModulePath+"...").Output()
	if err != nil {
		t.Fatal(err)
	}
	var pkgs []string
	for _, pkg := range strings.Fields(string(out)) {
		pkgs = append(pkgs, strings.TrimPrefix(pkg, areas.ModulePath))
	}
	if len(pkgs) < 50 {
		t.Fatalf("go list returned %d packages", len(pkgs))
	}
	for _, pkg := range unlisted(pkgs) {
		t.Errorf("%s is in no list of tools/coremap/areas: Go outside the block and its helpers", pkg)
	}
}
