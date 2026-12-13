package adeflow_test

import (
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/agentsandbox"
	"github.com/kirathecat/kira-studio/internal/agentsandbox/sandboxtest"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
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
		"bad name":       {agentmcp.LaunchAgentArgs{Name: "Reviewer", Worktree: wt}, `Try "reviewer".`},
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

	// A second worktree of the same repo makes a repo target ambiguous.
	second, err := f.app.W.AdeBoard.AddWorktree(ctx, call, agentmcp.AddWorktreeArgs{Repo: "api", Branch: "feat/second", Base: "main"})
	if err != nil {
		t.Fatalf("worktree.add: %v", err)
	}
	if _, err := spawn(agentmcp.LaunchAgentArgs{Name: "other", Repo: "api"}); err == nil || !strings.Contains(err.Error(), "has several worktrees on this task; give worktree") {
		t.Fatalf("spawn by repo = %v, want the several-worktrees refusal", err)
	}
	if _, err := spawn(agentmcp.LaunchAgentArgs{Name: "other", Worktree: second.Worktree}); err != nil {
		t.Fatalf("spawn by worktree: %v", err)
	}
	if n := f.openedCount(); n != 2 {
		t.Fatalf("opened %d windows, want 2", n)
	}
}

// agent.spawn sandbox confines the session to its worktree; take over keeps it; an unknown access
// starts nothing.
func TestAgentSpawnSandbox(t *testing.T) {
	fake := &sandboxtest.Fake{Dir: t.TempDir()}
	f := newSupFixture(t, []fakeagent.Action{{WaitFile: t.TempDir() + "/never"}}, flowharness.WithSandbox(fake))
	f.start(t)
	wt := branchOf(t, board(t, f.app), f.task.ID, f.repoID).Worktree
	real, err := filepath.EvalSymlinks(wt)
	if err != nil {
		t.Fatal(err)
	}
	spawn := func(name, sandbox string) (agentmcp.LaunchAgentResult, error) {
		return f.app.W.AdeBoard.LaunchAgent(ctx, f.orch, agentmcp.LaunchAgentArgs{Name: name, Worktree: wt, Prompt: "look", Sandbox: sandbox})
	}

	if _, err := spawn("bad", "off"); err == nil || !strings.Contains(err.Error(), "read or write") {
		t.Fatalf("sandbox off = %v, want a read or write refusal", err)
	}
	if n := f.openedCount(); n != 0 || len(fake.Policies()) != 0 {
		t.Fatalf("refused spawn opened %d windows and prepared %d sandboxes", n, len(fake.Policies()))
	}

	sessionOf := func(terminal string) adewire.Session {
		t.Helper()
		res, err := f.app.W.AdeTask.Sessions(ctx)
		if err != nil {
			t.Fatal(err)
		}
		for _, s := range res.Sessions {
			if s.TerminalID == terminal {
				return s
			}
		}
		t.Fatalf("no session on terminal %s", terminal)
		return adewire.Session{}
	}
	spawned := func(name, sandbox string) adewire.Session {
		t.Helper()
		if _, err := spawn(name, sandbox); err != nil {
			t.Fatalf("agent.spawn %s: %v", name, err)
		}
		f.mu.Lock()
		term := f.opened[len(f.opened)-1]
		f.mu.Unlock()
		s := sessionOf(term)
		waitSession(t, f.app, s.ID, "running")
		return s
	}

	w := spawned("writer", adewire.SandboxWrite)
	var pol agentsandbox.Policy
	for _, p := range fake.Policies() {
		if p.RunID == w.ID {
			pol = p
		}
	}
	if pol.Access != agentsandbox.AccessWrite || len(pol.Write) != 1 || pol.Write[0] != real || !pol.Network {
		t.Fatalf("write policy = %+v, want %s writable, network on", pol, real)
	}
	testx.WaitUntil(t, waitFor, func() bool {
		b := sessionByID(t, f.app, w.ID).Sandbox
		return b != nil && b.Access == "write"
	})

	r := spawned("reader", adewire.SandboxRead)
	testx.WaitUntil(t, waitFor, func() bool {
		b := sessionByID(t, f.app, r.ID).Sandbox
		return b != nil && b.Access == "read"
	})

	plain := spawned("plain", "")
	if sessionByID(t, f.app, plain.ID).Sandbox != nil {
		t.Fatal("a spawn without sandbox got a badge")
	}

	if err := f.app.W.AdeTask.CloseSession(ctx, adewire.CloseSessionArgs{SessionID: w.ID}); err != nil {
		t.Fatal(err)
	}
	waitSession(t, f.app, w.ID, "stopped")
	before := len(fake.Policies())
	if _, err := f.app.W.AdeTask.TakeOver(ctx, adewire.TakeOverArgs{SessionID: w.ID}); err != nil {
		t.Fatalf("TakeOver: %v", err)
	}
	if len(fake.Policies()) != before+1 {
		t.Fatalf("take over prepared %d sandboxes, want 1", len(fake.Policies())-before)
	}
	last := fake.Policies()[len(fake.Policies())-1]
	if last.RunID != w.ID || last.Access != agentsandbox.AccessWrite {
		t.Fatalf("take over policy = %+v, want write for %s", last, w.ID)
	}
}
