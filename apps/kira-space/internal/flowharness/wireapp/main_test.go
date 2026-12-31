package wireapp_test

import (
	"flag"
	"fmt"
	"os"
	"os/exec"
	"slices"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/testseam"
)

func TestMain(m *testing.M) {
	code := rig.Main(m)
	// A child run as a fake binary parses no flags.
	if code == 0 && flag.Parsed() && wholePackage() {
		code = uncovered()
	}
	os.Exit(code)
}

func wholePackage() bool {
	for _, name := range []string{"test.run", "test.skip", "test.list"} {
		if f := flag.Lookup(name); f != nil && f.Value.String() != "" {
			return false
		}
	}
	return os.Getenv(wireapp.EnvBackend) != "empty"
}

// uncovered names each seam table row no test sent over the wire.
func uncovered() int {
	code := 0
	for _, m := range slices.Concat(testseam.Calls, testseam.HostCalls) {
		// The boot probe needs an engine to probe.
		if wireapp.Covered(m.Name) || (m.Name == testseam.DockerBootProbe && exec.Command("docker", "info").Run() != nil) {
			continue
		}
		fmt.Fprintf(os.Stderr, "seam row never crossed the wire: %s\n", m.Name)
		code = 1
	}
	return code
}
