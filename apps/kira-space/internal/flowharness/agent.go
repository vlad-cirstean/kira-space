package flowharness

import (
	"context"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/internal/terminal"
)

// StartAgent creates a task on the code repo and starts an ad hoc agent session on a new branch,
// opening its terminal as the renderer does.
func (a *App) StartAgent(t testing.TB, title, codeRepoID, branch string) (adewire.Task, adewire.Launch) {
	t.Helper()
	ctx := context.Background()
	task, err := a.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{Title: title, CodeRepoIDs: []string{codeRepoID}})
	if err != nil {
		t.Fatalf("CreateTask: %v", err)
	}
	l := a.LaunchAgentOn(t, task.ID, codeRepoID, branch)
	a.OpenLaunch(t, l)
	return task, l
}

// LaunchAgentOn names the task's branch in the repo and starts an ad hoc agent session on it; the
// caller opens the terminal.
func (a *App) LaunchAgentOn(t testing.TB, taskID, codeRepoID, branch string) adewire.Launch {
	t.Helper()
	ctx := context.Background()
	b, err := a.W.AdeTask.Board(ctx)
	if err != nil {
		t.Fatalf("Board: %v", err)
	}
	var row *adewire.Branch
	for i := range b.Branches {
		if b.Branches[i].TaskID == taskID && b.Branches[i].CodeRepoID == codeRepoID {
			row = &b.Branches[i]
		}
	}
	if row == nil {
		t.Fatalf("task %s has no branch in repo %s", taskID, codeRepoID)
	}
	br, err := a.W.AdeTask.SetTaskBranch(ctx, adewire.SetTaskBranchArgs{BranchID: row.ID, Name: branch})
	if err != nil {
		t.Fatalf("SetTaskBranch: %v", err)
	}
	l, err := a.W.AdeTask.StartAdHoc(ctx, adewire.StartAdHocArgs{BranchID: br.ID})
	if err != nil {
		t.Fatalf("StartAdHoc: %v", err)
	}
	return l
}

// OpenLaunch opens the agent terminal a Launch describes.
func (a *App) OpenLaunch(t testing.TB, l adewire.Launch) {
	t.Helper()
	a.OpenAgent(t, terminal.OpenArgs{
		TerminalID: l.TerminalID, Cwd: l.Cwd, Cols: 100, Rows: 30, WindowKey: "w-main",
		Command: l.Command, LaunchKind: terminal.LaunchKindAgent,
	})
}

// OpenAgent opens an agent terminal and returns once the start fact it queued is written, so the
// next timeline event cannot land before it.
func (a *App) OpenAgent(t testing.TB, args terminal.OpenArgs) {
	t.Helper()
	if _, err := a.W.Terminal.Open(args); err != nil {
		t.Fatalf("Terminal.Open %s: %v", args.Command, err)
	}
	a.W.AdeBoard.SettleFacts()
}
