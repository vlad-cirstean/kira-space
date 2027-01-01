package adeflow_test

import (
	"os"
	"path/filepath"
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

func fakeFileOrEmpty(app *flowharness.App, name string) string {
	raw, err := os.ReadFile(filepath.Join(app.FakeDir, name))
	if err != nil {
		return ""
	}
	return string(raw)
}

func envOf(t *testing.T, raw string) map[string]string {
	t.Helper()
	out := map[string]string{}
	for _, l := range strings.Split(raw, "\n") {
		if l == "" {
			continue
		}
		kv, err := strconv.Unquote(l)
		if err != nil {
			t.Fatalf("env line %q: %v", l, err)
		}
		k, v, _ := strings.Cut(kv, "=")
		out[k] = v
	}
	return out
}
