package appflow_test

import (
	"os"
	"path/filepath"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/metrics"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// Backend half of the status bar metrics scenario: a running agent shows in Agents, totals sum App,
// Agents and Scripts.
func TestAppMetricsCountsAgents(t *testing.T) {
	app := wireapp.New(t)
	hold := filepath.Join(t.TempDir(), "hold")
	claude(app, map[string][]fakeagent.Action{"*": {{WaitFile: hold}}})
	repo, _ := cloneWithMain(app, filepath.Join(app.Work, "api"))
	rec := importRepo(t, app, repo.Dir)

	mark := app.Events.Mark()
	app.StartAgent(t, "Fix login", rec.ID, "feat/api-work")
	testx.WaitUntil(t, waitFor, func() bool {
		raw, _ := os.ReadFile(filepath.Join(app.FakeDir, "api-1.args"))
		return len(raw) > 0
	})

	s := app.WaitMetrics(t, mark, func(s metrics.Sample) bool {
		return s.Agents.ProcessCount >= 1 && s.Agents.MemoryBytes > 0
	}, waitFor)
	wireapp.CheckMetricsTotals(t, s)
	if s.Scripts.ProcessCount != 0 {
		t.Fatalf("agent filed under Scripts: %+v", s)
	}

	if err := os.WriteFile(hold, nil, 0o644); err != nil {
		t.Fatal(err)
	}
	mark = app.Events.Mark()
	app.WaitMetrics(t, mark, func(s metrics.Sample) bool { return s.Agents.ProcessCount == 0 }, waitFor)
}
