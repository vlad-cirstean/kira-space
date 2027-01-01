// layering_test.go guards the module-boundary rule: internal/bridge is the IPC transport layer, so
// no domain package below it imports it.
package internal_test

import (
	"testing"

	"github.com/kirathecat/kira-studio/internal/layeringtest"
)

const modulePrefix = "github.com/kirathecat/kira-studio/apps/kira-space/"

var packagesExemptFromBridgeCheck = map[string]bool{
	"internal":                       true,
	"internal/bridge":                true,
	"internal/appwire":               true,
	"internal/block":                 true, // the Go block's composition root
	"internal/appboot":               true,
	"internal/bridge/channeltypes":   true,
	"internal/flowharness":           true,
	"internal/testseam/standin":      true,
	"internal/ipcfixture":            true,
	"internal/flowharness/fakeagent": true,
	"internal/flows/gitflow":         true,
	"internal/flows/repoflow":        true,
	"internal/flows/adeflow":         true,
	"internal/flows/termflow":        true,
	"internal/flows/appflow":         true,
	"internal/flows/mobileflow":      true,
}

// adewire is a pure wire-type leaf the v2 ADE engine returns directly, so domain packages may
// import it; every other internal/bridge dependency stays banned.
func TestDomainPackagesDoNotImportBridge(t *testing.T) {
	layeringtest.RunAllowing(t, modulePrefix, packagesExemptFromBridgeCheck, []string{"/internal/bridge/adewire"})
}
