package githostflow_test

import (
	"os"
	"testing"

	hrig "github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
)

func TestMain(m *testing.M) { os.Exit(hrig.Main(m)) }
