package adeflow_test

import (
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
)

// agent.spawn starts a named agent in a task worktree through the window seam; bad arguments
// start nothing.
func TestAgentSpawn(t *testing.T) {
	f := newSupFixture(t, []fakeagent.Action{{WaitFile: t.TempDir() + "/never"}})
	f.start(t)
	wt := branchOf(t, board(t, f.app), f.task.ID, f.repoID).Worktree
	call := f.orch
	spawn := func(args agentmcp.LaunchAgentArgs) (agentmcp.LaunchAgentResult, error) {
		return f.app.W.AdeBoard.LaunchAgent(ctx, call, args)
	}

	for name, c := range map[string]struct {
		args agentmcp.LaunchAgentArgs
		want string
	}{
		"bad name":       {agentmcp.LaunchAgentArgs{Name: "Reviewer", Worktree: wt}, "lowercase letters"},
		"reserved name":  {agentmcp.LaunchAgentArgs{Name: "user", Worktree: wt}, "lowercase letters"},
		"no target":      {agentmcp.LaunchAgentArgs{Name: "helper"}, "exactly one of repo and worktree"},
		"both targets":   {agentmcp.LaunchAgentArgs{Name: "helper", Repo: "api", Worktree: wt}, "exactly one of repo and worktree"},
		"unknown effort": {agentmcp.LaunchAgentArgs{Name: "helper", Worktree: wt, Effort: "turbo"}, "effort"},
		"unknown model":  {agentmcp.LaunchAgentArgs{Name: "helper", Worktree: wt, Model: "no-such-model"}, "model"},
		"unknown agent":  {agentmcp.LaunchAgentArgs{Name: "helper", Worktree: wt, Provider: "nope"}, "unknown provider"},
		"foreign folder": {agentmcp.LaunchAgentArgs{Name: "helper", Worktree: "/tmp"}, "No worktree of this task matches"},
	} {
		if _, err := spawn(c.args); err == nil || !strings.Contains(err.Error(), c.want) {
			t.Errorf("%s: err = %v, want %q", name, err, c.want)
		}
	}
	if n := f.openedCount(); n != 0 {
		t.Fatalf("refused spawns opened %d windows", n)
	}

	res, err := spawn(agentmcp.LaunchAgentArgs{Name: "helper", Worktree: wt, Prompt: "look at the tests", Model: "sonnet", Effort: "high"})
	if err != nil {
		t.Fatalf("agent.spawn: %v", err)
	}
	if res.Name != "helper" || res.Model != "sonnet" || res.Effort != "high" || res.Worktree != wt {
		t.Fatalf("result = %+v, want helper on sonnet/high in %s", res, wt)
	}
	if f.openedCount() != 1 {
		t.Fatalf("opened %d windows, want 1", f.openedCount())
	}
	if _, err := spawn(agentmcp.LaunchAgentArgs{Name: "helper", Worktree: wt}); err == nil || !strings.Contains(err.Error(), "already running") {
		t.Fatalf("second spawn of helper = %v, want already running", err)
	}
	var ev adewire.TimelineEvent
	for _, e := range f.timeline(t).Events {
		if e.Kind == adewire.EventSpawn {
			ev = e
		}
	}
	if ev.Spawn == nil || ev.Spawn.Name != "helper" || ev.Spawn.Model != "sonnet" || ev.Spawn.Effort != "high" {
		t.Fatalf("spawn event = %+v, want helper on sonnet/high", ev)
	}
	f.app.Contract(t, krScenario, "Timeline#spawn", f.timeline(t), krMask)
}
