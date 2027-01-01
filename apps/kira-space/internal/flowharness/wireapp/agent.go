package wireapp

import (
	"context"
	"database/sql"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/terminal"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// launchWindow is the window key a launch's terminal opens in; no window needs to have it.
const launchWindow = "w-main"

// startFactTimeout bounds how long the start of an agent session takes to reach the timeline.
const startFactTimeout = 30 * time.Second

// StartAgent creates a task on the code repo and starts an ad hoc agent session on a new branch,
// opening its terminal as the renderer does.
func (a *App) StartAgent(t testing.TB, title, codeRepoID, branch string) (adewire.Task, adewire.Launch) {
	t.Helper()
	task, err := a.W.AdeTask.CreateTask(context.Background(), adewire.CreateTaskArgs{Title: title, CodeRepoIDs: []string{codeRepoID}})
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
	var id string
	for _, row := range b.Branches {
		if row.TaskID == taskID && row.CodeRepoID == codeRepoID {
			id = row.ID
		}
	}
	if id == "" {
		t.Fatalf("task %s has no branch in repo %s", taskID, codeRepoID)
	}
	br, err := a.W.AdeTask.SetTaskBranch(ctx, adewire.SetTaskBranchArgs{BranchID: id, Name: branch})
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
		TerminalID: l.TerminalID, Cwd: l.Cwd, Cols: 100, Rows: 30, WindowKey: launchWindow,
		Command: l.Command, LaunchKind: "agent",
	})
}

// OpenAgent opens an agent terminal and returns once the start of its session is on the task's
// timeline, so the next event cannot land before it. A terminal with no task session returns after
// the open.
func (a *App) OpenAgent(t testing.TB, args terminal.OpenArgs) {
	t.Helper()
	before := a.startEvents(t)
	if _, err := a.W.Terminal.Open(args); err != nil {
		t.Fatalf("Terminal.Open %s: %v", args.Command, err)
	}
	state, err := a.Test.TrackerState(context.Background(), testseam.TrackerStateArgs{TerminalID: args.TerminalID})
	if err != nil {
		t.Fatalf("TrackerState: %v", err)
	}
	if !state.Found || !a.hasTaskSession(t, state.RecordID) {
		return
	}
	testx.WaitUntil(a.t, startFactTimeout, func() bool { return a.startEvents(t)[state.RecordID] > before[state.RecordID] })
}

// startEvents counts the session start events on every timeline, by session record.
func (a *App) startEvents(t testing.TB) map[string]int {
	t.Helper()
	out := map[string]int{}
	a.ReadDB(func(db *sql.DB) {
		rows, err := db.Query("SELECT actor_session, count(*) FROM ade_task_events WHERE kind = 'session.start' GROUP BY actor_session")
		if err != nil {
			t.Fatal(err)
		}
		defer rows.Close()
		for rows.Next() {
			var id string
			var n int
			if err := rows.Scan(&id, &n); err != nil {
				t.Fatal(err)
			}
			out[id] = n
		}
		if err := rows.Err(); err != nil {
			t.Fatal(err)
		}
	})
	return out
}

func (a *App) hasTaskSession(t testing.TB, id string) (found bool) {
	t.Helper()
	a.ReadDB(func(db *sql.DB) {
		if err := db.QueryRow("SELECT EXISTS (SELECT 1 FROM ade_sessions WHERE id = ?)", id).Scan(&found); err != nil {
			t.Fatal(err)
		}
	})
	return found
}
