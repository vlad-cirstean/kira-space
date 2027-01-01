package dockerhost_test

import (
	"os"
	"testing"

	flowrig "github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
)

func TestMain(m *testing.M) { os.Exit(flowrig.Main(m)) }
