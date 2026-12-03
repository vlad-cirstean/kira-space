package flowtest

import (
	"os"
	"testing"
)

const EnvComplete = "KIRA_FLOW_COMPLETE"

// Complete skips a test unless the complete suite is on: permutation matrix, large histories and
// slow cases.
func Complete(t testing.TB) {
	t.Helper()
	if os.Getenv(EnvComplete) != "1" {
		t.Skip("complete flow suite only: set " + EnvComplete + "=1")
	}
}
