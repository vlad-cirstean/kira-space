package claude

import (
	"encoding/json"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/internal/approvals"
	"github.com/kirathecat/kira-studio/internal/terminal"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// openOrchestrator starts the task's TUI session on a branch of its own: the launch with no run is
// the orchestrator. It returns the launch and the event mark taken before it opened.
func (f *adeFixture) openOrchestrator(t *testing.T, task adewire.Task, branch string) (adewire.Launch, int) {
	t.Helper()
	b, err := f.W.AdeTask.Board(ctx)
	if err != nil {
		t.Fatal(err)
	}
	var row adewire.Branch
	for _, br := range b.Branches {
		if br.TaskID == task.ID && br.CodeRepoID == f.repoID {
			row = br
		}
	}
	br, err := f.W.AdeTask.SetTaskBranch(ctx, adewire.SetTaskBranchArgs{BranchID: row.ID, Name: branch})
	if err != nil || br.Worktree == "" {
		t.Fatalf("SetTaskBranch = %+v, %v", br, err)
	}
	launch, err := f.W.AdeTask.StartAdHoc(ctx, adewire.StartAdHocArgs{BranchID: br.ID})
	if err != nil {
		t.Fatal(err)
	}
	f.seedClaudeJSON(t, f.repo.Dir, launch.Cwd)
	mark := f.Events.Mark()
	if _, err := f.W.Terminal.Open(terminal.OpenArgs{
		TerminalID: launch.TerminalID, WindowKey: window, Cwd: launch.Cwd, Cols: 120, Rows: 40,
		Command: launch.Command, LaunchKind: terminal.LaunchKindAgent,
	}); err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = f.W.Terminal.Close(terminal.CloseArgs{TerminalID: launch.TerminalID}) })
	f.waitAgentEvent(t, mark, launch.TerminalID, "SessionStart", 60*time.Second)
	time.Sleep(2 * time.Second)
	return launch, mark
}

// waitTurns waits until the session has ended n turns since mark.
func (f *adeFixture) waitTurns(t *testing.T, mark int, terminalID string, n int) {
	t.Helper()
	testx.WaitUntil(t, 3*time.Minute, func() bool {
		stops := 0
		for _, e := range f.agentEvents(t, mark, terminalID) {
			if e.Event == "Stop" {
				stops++
			}
		}
		return stops >= n
	})
}

func (f *adeFixture) timelineOf(t *testing.T, taskID string) adewire.TaskTimeline {
	t.Helper()
	tl, err := f.W.AdeTask.Timeline(ctx, adewire.TaskArgs{TaskID: taskID})
	if err != nil {
		t.Fatalf("Timeline: %v", err)
	}
	return tl
}

// TestAdeOrchestrator drives a task's TUI orchestrator: create_task and its approval, then the
// step list through state, then state.yaml.
func TestAdeOrchestrator(t *testing.T) {
	f := newAdeFixture(t, nil)
	const brief = "Create hello.txt containing hi, commit it and hand back the file name."
	f.saveWorkflow(t, "flow", agentStepYAML+manualStepYAML)
	f.saveWorkflow(t, "orch", manualStepYAML)
	orch, err := f.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{Title: "Real orchestrator", WorkflowID: "orch", CodeRepoIDs: []string{f.repoID}})
	if err != nil {
		t.Fatalf("CreateTask: %v", err)
	}
	launch, mark := f.openOrchestrator(t, orch, "feat/real-orchestrator")
	folder, err := f.W.AdeTask.DetailsFolder(ctx, adewire.DiskChangesArgs{TaskID: orch.ID})
	if err != nil {
		t.Fatal(err)
	}
	if err := f.W.AdeTask.Send(ctx, adewire.SendArgs{SessionID: launch.SessionID, Message: "You orchestrate this task. " +
		"1. Call create_task once with title Hello child, workflow flow, repos [{repo: api, base: main}] and brief: " + brief + " Wait for the answer. " +
		"2. Call state with action steps.set and args {steps: [{name: Spawn}, {name: Wait}]}. " +
		"3. Call state with action step.enter and args {name: Spawn}. " +
		"4. Read " + filepath.Join(folder.Path, "state.yaml") + " and reply done. Do not wait for the child."}); err != nil {
		t.Fatalf("Send: %v", err)
	}

	var item approvals.Item
	testx.WaitUntil(t, 3*time.Minute, func() bool {
		items, err := f.W.ApprovalsSvc.List()
		if err != nil {
			return false
		}
		for _, it := range items {
			if it.Kind == approvals.KindTaskCreate {
				item = it
				return true
			}
		}
		return false
	})
	var pl struct {
		ParentTaskID string `json:"parentTaskId"`
		Title        string `json:"title"`
		Workflow     struct {
			ID string `json:"id"`
		} `json:"workflow"`
		Repos []struct {
			Name string `json:"name"`
			Base string `json:"base"`
		} `json:"repos"`
		Brief string `json:"brief"`
	}
	if err := json.Unmarshal(item.Payload, &pl); err != nil {
		t.Fatal(err)
	}
	if pl.ParentTaskID != orch.ID || pl.Title != "Hello child" || pl.Workflow.ID != "flow" || len(pl.Repos) != 1 || pl.Repos[0].Name != "api" || pl.Repos[0].Base != "main" || !strings.Contains(pl.Brief, "hello.txt") {
		t.Fatalf("payload = %+v, want the child the prompt describes", pl)
	}
	res, err := f.W.ApprovalsSvc.Answer(approvals.AnswerArgs{IDs: []string{item.ID}, Approve: true})
	if err != nil || len(res) != 1 || res[0].Error != "" {
		t.Fatalf("Approve = %+v, %v", res, err)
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
	hs, err := f.W.AdeTask.Handovers(ctx, adewire.TaskArgs{TaskID: children[0].ID})
	if err != nil || len(hs.Handovers) != 1 || hs.Handovers[0].Source != "orchestrator" || !strings.Contains(hs.Handovers[0].Body, "hello.txt") {
		t.Fatalf("child handovers = %+v, %v, want the brief", hs, err)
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

