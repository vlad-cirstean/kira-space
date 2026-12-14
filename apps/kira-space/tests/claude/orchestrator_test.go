package claude

import (
	"encoding/json"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/internal/approvals"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// TestAdeOrchestrator drives a task's TUI orchestrator: create_task and its approval, then the
// step list through state, then state.yaml.
func TestAdeOrchestrator(t *testing.T) {
	f := newAdeFixture(t, nil)
	const brief = "Create hello.txt containing hi, commit it and hand back the file name."
	orch := f.createTask(t, "Real orchestrator")
	launch, mark := f.openOrchestrator(t, orch, "feat/real-orchestrator")
	folder, err := f.W.AdeTask.DetailsFolder(ctx, adewire.DiskChangesArgs{TaskID: orch.ID})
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
		Repos        []struct {
			Name string `json:"name"`
			Base string `json:"base"`
		} `json:"repos"`
		Brief string `json:"brief"`
	}
	if err := json.Unmarshal(item.Payload, &pl); err != nil {
		t.Fatal(err)
	}
	if pl.ParentTaskID != orch.ID || pl.Title != "Hello child" || len(pl.Repos) != 1 || pl.Repos[0].Name != "api" || pl.Repos[0].Base != "main" || !strings.Contains(pl.Brief, "hello.txt") {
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

// TestAdeStartTask starts a task's orchestrator with a repo and no branch: it works in the repo's
// main checkout and makes its own branch through state worktree.add.
func TestAdeStartTask(t *testing.T) {
	f := newAdeFixture(t, nil)
	task := f.createTask(t, "Start without a branch")
	launch, err := f.W.AdeTask.StartTask(ctx, adewire.StartTaskArgs{TaskID: task.ID})
	if err != nil {
		t.Fatal(err)
	}
	if launch.Cwd != f.repo.Dir {
		t.Fatalf("launch cwd = %q, want the repo main checkout %q", launch.Cwd, f.repo.Dir)
	}
	launch, mark := f.openLaunch(t, launch)
	if err := f.W.AdeTask.Send(ctx, adewire.SendArgs{SessionID: launch.SessionID, Message: "Call state with action worktree.add and args " +
		"{repo: api, branch: feat/start-task, base: main}, then reply done."}); err != nil {
		t.Fatalf("Send: %v", err)
	}
	f.waitTurns(t, mark, launch.TerminalID, 1)
	row := f.branchRow(t, task.ID)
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
