package adeflow_test

import (
	"path/filepath"
	"slices"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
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
	f.waitAgentStarted(t, "helper")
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

// A spawned agent has no sandbox of its own: it takes the task's, the owner's choice; take over
// reads the task's setting again.
func TestAgentSpawnTaskSandbox(t *testing.T) {
	fake := &sandboxtest.Fake{Dir: t.TempDir()}
	f := newSupFixture(t, []fakeagent.Action{{WaitFile: t.TempDir() + "/never"}}, flowharness.WithSandbox(fake))
	f.start(t)
	wt := branchOf(t, board(t, f.app), f.task.ID, f.repoID).Worktree
	real, err := filepath.EvalSymlinks(wt)
	if err != nil {
		t.Fatal(err)
	}
	setSandbox := func(access string, harden ...bool) {
		t.Helper()
		sd := adewire.LaunchSandbox{Access: access, Harden: len(harden) > 0 && harden[0], Network: adewire.SandboxNetworkOn, Hosts: []string{}}
		args := adewire.UpdateTaskArgs{TaskID: f.task.ID, Patch: adewire.TaskPatch{Sandbox: &sd}}
		if _, err := f.app.W.AdeTask.UpdateTask(ctx, args); err != nil {
			t.Fatalf("UpdateTask sandbox %s: %v", access, err)
		}
		if sd.Harden {
			f.app.Contract(t, "ade-task-sandbox", "args:AdeTaskService.UpdateTask", args)
		}
	}
	spawned := func(name string) adewire.Session {
		t.Helper()
		if _, err := f.app.W.AdeBoard.LaunchAgent(ctx, f.orch, agentmcp.LaunchAgentArgs{Name: name, Worktree: wt, Prompt: "look"}); err != nil {
			t.Fatalf("agent.spawn %s: %v", name, err)
		}
		f.mu.Lock()
		term := f.opened[len(f.opened)-1]
		f.mu.Unlock()
		res, err := f.app.W.AdeTask.Sessions(ctx)
		if err != nil {
			t.Fatal(err)
		}
		for _, s := range res.Sessions {
			if s.TerminalID == term {
				waitSession(t, f.app, s.ID, "running")
				return s
			}
		}
		t.Fatalf("no session on terminal %s", term)
		return adewire.Session{}
	}

	plain := spawned("plain")
	if len(fake.Policies()) != 0 || sessionByID(t, f.app, plain.ID).Sandbox != nil {
		t.Fatalf("a task with no sandbox prepared %d policies", len(fake.Policies()))
	}

	setSandbox(adewire.SandboxWrite)
	w := spawned("writer")
	var pol agentsandbox.Policy
	for _, p := range fake.Policies() {
		if p.RunID == w.ID {
			pol = p
		}
	}
	if pol.Access != agentsandbox.AccessWrite || !slices.Contains(pol.Write, real) || !pol.NetworkOn() {
		t.Fatalf("write policy = %+v, want %s writable, network on", pol, real)
	}
	testx.WaitUntil(t, waitFor, func() bool {
		b := sessionByID(t, f.app, w.ID).Sandbox
		return b != nil && b.Access == "write"
	})

	setSandbox(adewire.SandboxRead)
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
	if last.RunID != w.ID || last.Access != agentsandbox.AccessRead {
		t.Fatalf("take over policy = %+v, want the task's read for %s", last, w.ID)
	}

	setSandbox(adewire.SandboxWrite, true)
	h := spawned("hardened")
	for _, p := range fake.Policies() {
		if p.RunID == h.ID && !p.Harden {
			t.Fatalf("hardened task policy = %+v, want Harden", p)
		}
	}
	testx.WaitUntil(t, waitFor, func() bool { return sessionByID(t, f.app, h.ID).Sandbox != nil })
}

// A step agent launched by the board carries agent.spawn only while the owner's stepAgentsSpawn is
// on (the default).
func TestStepAgentSpawnGrant(t *testing.T) {
	for name, on := range map[string]bool{"on": true, "off": false} {
		t.Run(name, func(t *testing.T) {
			spawn := stateCall("agent.spawn", map[string]any{"name": "helper", "repo": "api", "prompt": "go"})
			f := newSupFixture(t, []fakeagent.Action{{MCP: []fakeagent.MCPCall{spawn}}, {WaitFile: filepath.Join(t.TempDir(), "never")}})
			setAgentRules(t, f.app, model.AgentPatch{StepAgentsSpawn: ptr(on)})
			wt := branchOf(t, board(t, f.app), f.task.ID, f.repoID).Worktree
			if _, err := f.app.W.AdeBoard.LaunchAgent(ctx, f.orch, agentmcp.LaunchAgentArgs{Name: "impl", Worktree: wt, Prompt: "go"}); err != nil {
				t.Fatalf("agent.spawn impl: %v", err)
			}
			reply, errText := stateReply(t, f.app, "mcp-agent.spawn-1.json")
			refused := errText != "" || replyItem(t, reply)["status"] == "invalid"
			if on == refused {
				t.Fatalf("step agent spawn = %v %q, refused = %v, want refused = %v", reply, errText, refused, !on)
			}
		})
	}
}

// A step agent switches its worktree's branch through state: the git actions are no orchestrator
// privilege.
func TestStepAgentStateBranchSwitch(t *testing.T) {
	sw := stateCall("branch.switch", map[string]any{"branch": "feat/step-switch", "base": "main"})
	f := newSupFixture(t, []fakeagent.Action{{MCP: []fakeagent.MCPCall{sw}}, {WaitFile: filepath.Join(t.TempDir(), "never")}})
	wt := branchOf(t, board(t, f.app), f.task.ID, f.repoID).Worktree
	if _, err := f.app.W.AdeBoard.LaunchAgent(ctx, f.orch, agentmcp.LaunchAgentArgs{Name: "impl", Worktree: wt, Prompt: "go"}); err != nil {
		t.Fatalf("agent.spawn impl: %v", err)
	}
	reply, errText := stateReply(t, f.app, "mcp-branch.switch-1.json")
	if errText != "" || replyItem(t, reply)["status"] != "done" {
		t.Fatalf("step agent branch.switch = %v %q, want done", reply, errText)
	}
	if got := gitOut(t, wt, "rev-parse", "--abbrev-ref", "HEAD"); got != "feat/step-switch" {
		t.Fatalf("worktree branch = %s, want feat/step-switch", got)
	}
}
