package claude

import (
	"path/filepath"
	"strings"
	"testing"
	"time"

	coreade "github.com/kirathecat/kira-studio/apps/kira-space/internal/ade"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// TestAdeOrchestrator drives a task's TUI orchestrator: create_task (made at once by default),
// then the step list through state, then state.yaml. Then the child is marked done and the idle
// parent answers the message that tells it.
func TestAdeOrchestrator(t *testing.T) {
	// Bash is allowed: a shell read outside the session's folders asks by design, and the woken
	// parent may pick one.
	f := newAdeFixture(t, allowShell)
	const brief = "Create hello.txt containing hi, commit it and hand back the file name."
	orch := f.createTask(t, "Real orchestrator")
	launch, mark := f.openOrchestrator(t, orch, "feat/real-orchestrator")
	folder, err := f.W.AdeTask.DetailsFolder(ctx, adewire.TaskArgs{TaskID: orch.ID})
	if err != nil {
		t.Fatal(err)
	}
	if err := f.W.AdeTask.Send(ctx, adewire.SendArgs{SessionID: launch.SessionID, Message: "You orchestrate this task. " +
		"1. Call create_task once with title Hello child, repos [{repo: api, base: main}] and brief: " + brief + " Wait for the answer. " +
		"2. Call state with action steps.set and args {steps: [{name: Spawn}, {name: Wait}]}. " +
		"3. Call state with action step.enter and args {name: Spawn}. " +
		"4. Read " + filepath.Join(folder.Path, "state.yaml") + " and reply done. Do not wait for the child."}); err != nil {
		t.Fatalf("Send: %v", err)
	}

	f.waitTurns(t, mark, launch.TerminalID, 1)
	tl := f.timelineOf(t, orch.ID)
	if got := stepNames(tl); got != "Spawn,Wait" || tl.Current != "Spawn" {
		t.Fatalf("timeline steps = %q current = %q, want Spawn,Wait on Spawn:\n%s", got, tl.Current, tl.StepsText)
	}

	b, err := f.W.AdeTask.Board(ctx)
	if err != nil {
		t.Fatal(err)
	}
	var children []adewire.Task
	for _, tk := range b.Tasks {
		if tk.ParentID == orch.ID {
			children = append(children, tk)
		}
	}
	if len(children) != 1 || children[0].Title != "Hello child" || children[0].Kind != "task" {
		t.Fatalf("children = %+v, want one task Hello child", children)
	}
	var auto int
	for _, e := range tl.Events {
		if e.Kind == adewire.EventAutoAccept && e.ChildID == children[0].ID {
			auto++
		}
	}
	if auto != 1 {
		t.Fatalf("auto.accept events naming the child = %d, want 1", auto)
	}
	hs, err := f.W.AdeTask.Handovers(ctx, adewire.TaskArgs{TaskID: children[0].ID})
	if err != nil || len(hs.Handovers) != 1 || hs.Handovers[0].Source != "orchestrator" || !strings.Contains(hs.Handovers[0].Body, "hello.txt") {
		t.Fatalf("child handovers = %+v, %v, want the brief", hs, err)
	}

	done, told := true, f.Events.Mark()
	if _, err := f.W.AdeTask.UpdateTask(ctx, adewire.UpdateTaskArgs{TaskID: children[0].ID, Patch: adewire.TaskPatch{Done: &done}}); err != nil {
		t.Fatalf("UpdateTask: %v", err)
	}
	f.waitTurns(t, told, launch.TerminalID, 1)
	f.waitDelivered(t, orch.ID)
	// The child was made after this session started: Kira answers the read of its folder.
	for _, e := range f.agentEvents(t, told, launch.TerminalID) {
		if e.Event == "PreToolUse" {
			t.Logf("woken parent used %s", e.ToolName)
		}
		if e.Event == "Notification" && e.NotificationType == "permission_prompt" {
			t.Fatalf("the woken parent asked the user: %s", e.Message)
		}
	}
	f.requireCostUnder(t)
}

// TestAdeStartTask starts a task's orchestrator with a repo and no branch: it works in the repo's
// main checkout and makes its own branch with git worktree add in Bash.
func TestAdeStartTask(t *testing.T) {
	f := newAdeFixture(t, allowGitExec)
	task := f.createTask(t, "Start without a branch")
	launch, err := f.W.AdeTask.StartTask(ctx, adewire.StartTaskArgs{TaskID: task.ID})
	if err != nil {
		t.Fatal(err)
	}
	if launch.Cwd != f.repo.Dir {
		t.Fatalf("launch cwd = %q, want the repo main checkout %q", launch.Cwd, f.repo.Dir)
	}
	launch, mark := f.openLaunch(t, launch)
	if err := f.W.AdeTask.Send(ctx, adewire.SendArgs{SessionID: launch.SessionID, Message: "In Bash, run git worktree add -b feat/start-task " + filepath.Join(coreade.TaskWorktreeRoot(f.Home, task.ID), "api", "wt1") +
		" main in the api repo, then reply done."}); err != nil {
		t.Fatalf("Send: %v", err)
	}
	f.waitTurns(t, mark, launch.TerminalID, 1)
	var row adewire.Branch
	testx.WaitUntil(t, 15*time.Second, func() bool {
		row = f.branchRow(t, task.ID)
		return row.Name != ""
	})
	if row.Name != "feat/start-task" || row.Worktree == "" {
		t.Fatalf("row = %q at %q, want feat/start-task with a worktree", row.Name, row.Worktree)
	}
	f.requireCostUnder(t)
}

func stepNames(tl adewire.TaskTimeline) string {
	names := make([]string, len(tl.Steps))
	for i, s := range tl.Steps {
		names[i] = s.Name
	}
	return strings.Join(names, ",")
}
