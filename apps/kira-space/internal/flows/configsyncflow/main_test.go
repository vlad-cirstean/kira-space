package configsyncflow_test

import (
	"os"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
)

func TestMain(m *testing.M) { os.Exit(rig.Main(m)) }
