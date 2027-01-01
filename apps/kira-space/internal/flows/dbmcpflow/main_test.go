package dbmcpflow

import (
	"os"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
)

func TestMain(m *testing.M) {
	code := rig.Main(m)
	stopFixtures()
	os.Exit(code)
}
