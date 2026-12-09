package hosts_test

import (
	"os"
	"testing"

	"github.com/kirathecat/kira-studio/internal/runner/runnertest"
)

// The test binary also stands in for `kira-runner --stdio` and `daemon`, so the manager tests run
// a real runner behind a stand-in engine.
func TestMain(m *testing.M) {
	if code, ok := runnertest.StdioMain(os.Args); ok {
		os.Exit(code)
	}
	runnertest.Main(m)
}
