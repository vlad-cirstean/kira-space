package adeflow_test

import (
	"github.com/kirathecat/kira-studio/internal/prompts"
	"strconv"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
)

// What spaceops_test.go still needs on the old harness.

var opMask = flowharness.Mask("id", "startedAt", "durationMs", "parentId", "taskId", "steps")

func opsNow(t *testing.T, app *flowharness.App) []oplog.Record {
	t.Helper()
	rows, err := app.W.Ops.Recent(bridge.OpsRecentArgs{Limit: 500})
	if err != nil {
		t.Fatal(err)
	}
	return rows
}

func atoi(t *testing.T, s string) int {
	t.Helper()
	n, err := strconv.Atoi(strings.TrimSpace(s))
	if err != nil {
		t.Fatalf("pid %q: %v", s, err)
	}
	return n
}

func grantRows(t *testing.T, app *flowharness.App) int {
	t.Helper()
	var n int
	if err := app.DB().QueryRow(`SELECT COUNT(*) FROM runner_grants`).Scan(&n); err != nil {
		t.Fatal(err)
	}
	return n
}

func promptOf(app *flowharness.App, kind prompts.Kind) []prompts.Routed {
	var out []prompts.Routed
	for _, p := range app.W.Prompts.List() {
		if p.Kind == kind {
			out = append(out, p)
		}
	}
	return out
}
