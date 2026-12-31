package flowharness

import (
	"os"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appwire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
)

// Main is every flow package's TestMain body: os.Exit(flowharness.Main(m)).
func Main(m *testing.M) int {
	if code, ok := appwire.RunArgvShim(os.Args); ok {
		return code
	}
	return rig.Main(m)
}
