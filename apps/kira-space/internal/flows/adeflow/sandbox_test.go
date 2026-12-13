package adeflow_test

import (
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/agentsandbox/sandboxtest"
)

// agent sandbox. Contract ade-sandbox: tests/ui/ade-v2-sandbox.spec.ts reads these.

const sbScenario = "ade-sandbox"

var sbMask = flowharness.Mask("id", "taskId", "branchId", "sessionId", "startedAt", "finishedAt", "createdAt", "exitCode", "attempt", "at", "profile")

func mustLack(t *testing.T, what, got string, nots ...string) {
	t.Helper()
	for _, n := range nots {
		if strings.Contains(got, n) {
			t.Fatalf("%s has %q:\n%s", what, n, got)
		}
	}
}

// manual session steps take a sandbox. Contract ade-sandbox.

var sbSessionMask = flowharness.Mask("id", "taskId", "branchId", "agentSessionId", "terminalId", "startedAt", "lastActiveAt", "at", "profile")

// manualSbFx is a task with a manual session step, every interactive call held open.
type manualSbFx struct {
	*taskFixture
	fake *sandboxtest.Fake
}
