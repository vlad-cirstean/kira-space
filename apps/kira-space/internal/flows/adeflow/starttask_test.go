package adeflow_test

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
)

const startScenario = "ade-start-task"

var startMask = flowharness.Mask("sessionId", "terminalId", "command", "cwd")

// startFixture is a task whose fake agent holds until the test releases it.
func startFixture(t *testing.T, repos int) (*flowharness.App, adewire.Task, []adewire.Branch, string) {
	t.Helper()
	hold := filepath.Join(t.TempDir(), "hold")
	app := flowharness.New(t, flowharness.WithTrackerGrace(time.Second))
	claude(app, map[string][]fakeagent.Action{"*": {{WaitFile: hold}, {Name: "sleep"}}})
	t.Cleanup(func() { _ = os.WriteFile(hold, nil, 0o644) })
	var repoIDs []string
	var dirs []string
	for _, name := range []string{"api", "web"}[:repos] {
		repo, _ := cloneWithMain(app, filepath.Join(app.Work, name))
		repoIDs = append(repoIDs, importRepo(t, app, repo.Dir).ID)
		dirs = append(dirs, repo.Dir)
	}
	task := createTask(t, app, "Fix login", repoIDs...)
	var rows []adewire.Branch
	for _, id := range repoIDs {
		rows = append(rows, branchOf(t, board(t, app), task.ID, id))
	}
	first := ""
	if len(dirs) > 0 {
		first = dirs[0]
	}
	return app, task, rows, first
}

func orchestratorOf(t *testing.T, app *flowharness.App, taskID string) string {
	t.Helper()
	return taskOf(t, board(t, app), taskID).Orchestrator.State
}

// A task with a repo and no branch starts in the repo's main checkout, the session bound to no
// row; the row can then get its own branch. Contract ade-start-task:
// tests/ui/ade-v2-task-start.spec.ts reads these.
func TestStartTaskNoBranch(t *testing.T) {
	app, task, rows, repoDir := startFixture(t, 1)
	app.W.Windows.Add(sessionWindow, 0, nil, func() {})

	bd := board(t, app)
	if got := orchestratorOf(t, app, task.ID); got != adewire.OrchestratorOff {
		t.Fatalf("fresh orchestrator = %q, want off", got)
	}
	app.Contract(t, startScenario, "Board#fresh", map[string]any{"task": taskOf(t, bd, task.ID), "branches": rows},
		flowharness.Mask("id", "taskId", "codeRepoId", "createdAt", "updatedAt", "addedAt", "orderRev", "position"))

	args := adewire.StartTaskArgs{TaskID: task.ID}
	app.Contract(t, startScenario, "args:AdeTaskService.StartTask", args)
	launch, err := app.W.AdeTask.StartTask(ctx, args)
	if err != nil {
		t.Fatal(err)
	}
	app.Contract(t, startScenario, "AdeTaskService.StartTask", launch, startMask)
	if want, _ := filepath.EvalSymlinks(repoDir); launch.Cwd != repoDir && launch.Cwd != want {
		t.Fatalf("launch cwd = %q, want the repo main checkout %q", launch.Cwd, repoDir)
	}
	openLaunch(t, app, launch)
	s := waitSession(t, app, launch.SessionID, "running")
	if s.Mode != "tui" || s.TaskID != task.ID || s.BranchID != "" {
		t.Fatalf("session = %+v, want a task-level tui", s)
	}
	if raw, _ := os.ReadFile(filepath.Join(app.FakeDir, "api-1.prompt")); strings.TrimSpace(string(raw)) != "" {
		t.Fatalf("StartTask session got a first prompt:\n%s", raw)
	}
	testx.WaitUntil(t, waitFor, func() bool {
		got := orchestratorOf(t, app, task.ID)
		return got == adewire.OrchestratorLive || got == adewire.OrchestratorBusy
	})

	_, err = app.W.AdeTask.StartTask(ctx, args)
	if errCode(err) != "E_BAD_REQUEST" || !strings.Contains(err.Error(), "the orchestrator is already running; open it") {
		t.Fatalf("second StartTask = %v, want E_BAD_REQUEST: already running", err)
	}
	app.Contract(t, startScenario, "error:AdeTaskService.StartTask#running", err.Error())

	// The orchestrator makes the row's branch; the row stays free for its own session.
	res, err := app.W.AdeBoard.AddWorktree(ctx, agentmcp.SpaceCall{TaskID: task.ID}, agentmcp.AddWorktreeArgs{Repo: "api", Branch: "feat/start-task", Base: "main"})
	if err != nil {
		t.Fatalf("worktree.add: %v", err)
	}
	row := branchOf(t, board(t, app), task.ID, rows[0].CodeRepoID)
	if row.Name != "feat/start-task" || row.Worktree != res.Worktree {
		t.Fatalf("row = %q at %q, want feat/start-task at %q", row.Name, row.Worktree, res.Worktree)
	}
	_, err = app.W.AdeTask.StartAdHoc(ctx, adewire.StartAdHocArgs{BranchID: row.ID})
	if strings.Contains(errString(err), "a session is already open on") {
		t.Fatalf("the row is blocked by the task-level orchestrator: %v", err)
	}
}

func errString(err error) string {
	if err == nil {
		return ""
	}
	return err.Error()
}

// With no repo the agent works in the neutral task folder.
func TestStartTaskRepoless(t *testing.T) {
	app, task, _, _ := startFixture(t, 0)
	app.W.Windows.Add(sessionWindow, 0, nil, func() {})
	launch, err := app.W.AdeTask.StartTask(ctx, adewire.StartTaskArgs{TaskID: task.ID})
	if err != nil {
		t.Fatal(err)
	}
	want := filepath.Join(app.SpaceHome, "ade", "tasks", task.ID)
	if launch.Cwd != want {
		t.Fatalf("launch cwd = %q, want %q", launch.Cwd, want)
	}
	if info, err := os.Stat(want); err != nil || !info.IsDir() {
		t.Fatalf("task folder %s: %v", want, err)
	}
	openLaunch(t, app, launch)
	if s := waitSession(t, app, launch.SessionID, "running"); s.BranchID != "" {
		t.Fatalf("session = %+v, want a task-level tui", s)
	}
}

// A row with a worktree keeps its session bound to the row, as before.
func TestStartTaskWorktree(t *testing.T) {
	app, task, rows, _ := startFixture(t, 1)
	app.W.Windows.Add(sessionWindow, 0, nil, func() {})
	br, err := app.W.AdeTask.SetTaskBranch(ctx, adewire.SetTaskBranchArgs{BranchID: rows[0].ID, Name: "feat/api-start"})
	if err != nil || br.Worktree == "" {
		t.Fatalf("SetTaskBranch = %+v, %v", br, err)
	}
	launch, err := app.W.AdeTask.StartTask(ctx, adewire.StartTaskArgs{TaskID: task.ID})
	if err != nil {
		t.Fatal(err)
	}
	if launch.Cwd != br.Worktree {
		t.Fatalf("launch cwd = %q, want the worktree %q", launch.Cwd, br.Worktree)
	}
	openLaunch(t, app, launch)
	if s := waitSession(t, app, launch.SessionID, "running"); s.BranchID != br.ID {
		t.Fatalf("session = %+v, want one bound to %s", s, br.ID)
	}
}

// Take over of a stopped branchless orchestrator resumes in the recorded folder.
func TestStartTaskTakeOver(t *testing.T) {
	hold := filepath.Join(t.TempDir(), "hold")
	app := flowharness.New(t, flowharness.WithTrackerGrace(time.Second))
	claude(app, map[string][]fakeagent.Action{"*": {{WaitFile: hold}, {Name: "sleep"}}})
	t.Cleanup(func() { _ = os.WriteFile(hold, nil, 0o644) })
	app.W.Windows.Add(sessionWindow, 0, nil, func() {})
	task := createTask(t, app, "Loose end")
	launch, err := app.W.AdeTask.StartTask(ctx, adewire.StartTaskArgs{TaskID: task.ID})
	if err != nil {
		t.Fatal(err)
	}
	openLaunch(t, app, launch)
	waitSession(t, app, launch.SessionID, "running")
	if err := os.WriteFile(hold, nil, 0o644); err != nil {
		t.Fatal(err)
	}
	waitSession(t, app, launch.SessionID, "stopped")
	testx.WaitUntil(t, waitFor, func() bool { return orchestratorOf(t, app, task.ID) == adewire.OrchestratorOff })
	back, err := app.W.AdeTask.TakeOver(ctx, adewire.TakeOverArgs{SessionID: launch.SessionID})
	if err != nil || back.Cwd != launch.Cwd || !strings.Contains(back.Command, "--resume") {
		t.Fatalf("TakeOver = %+v, %v, want a resume in %s", back, err, launch.Cwd)
	}
}

// Start works while a spawned agent runs on the orchestrator's row: only a second orchestrator is
// refused.
func TestStartTaskBesideSpawnedAgent(t *testing.T) {
	f := newSupFixture(t, []fakeagent.Action{{WaitFile: filepath.Join(t.TempDir(), "never")}})
	f.app.W.Windows.Add(sessionWindow, 0, nil, func() {})
	orch := f.start(t)
	wt := branchOf(t, board(t, f.app), f.task.ID, f.repoID).Worktree
	if _, err := f.app.W.AdeBoard.LaunchAgent(ctx, f.orch, agentmcp.LaunchAgentArgs{Name: "impl", Worktree: wt, Prompt: "go"}); err != nil {
		t.Fatalf("agent.spawn: %v", err)
	}
	if err := f.app.W.AdeTask.CloseSession(ctx, adewire.CloseSessionArgs{SessionID: orch.SessionID}); err != nil {
		t.Fatal(err)
	}
	testx.WaitUntil(t, waitFor, func() bool { return orchestratorOf(t, f.app, f.task.ID) == adewire.OrchestratorOff })
	launch, err := f.app.W.AdeTask.StartTask(ctx, adewire.StartTaskArgs{TaskID: f.task.ID})
	if err != nil {
		t.Fatalf("StartTask beside a running agent = %v", err)
	}
	if launch.Cwd != wt {
		t.Fatalf("launch cwd = %q, want the row worktree %q", launch.Cwd, wt)
	}
}

// A review task has no orchestrator to start.
func TestStartTaskReviewRefused(t *testing.T) {
	app := flowharness.New(t)
	app.W.Windows.Add(sessionWindow, 0, nil, func() {})
	repo := app.NewRepo("api")
	repo.Commit("base", map[string]string{"a.txt": "base\n"})
	repo.Git("checkout", "-q", "-b", "sara/topic", "main")
	repo.Commit("topic", map[string]string{"b.txt": "topic\n"})
	repo.Checkout("main")
	repo.Git("config", "user.email", "me@example.com")
	rec := importRepo(t, app, repo.Dir)
	res, err := app.W.AdeTask.AddExistingBranch(ctx, adewire.AddExistingBranchArgs{CodeRepoID: rec.ID, Name: "sara/topic"})
	if err != nil || res.Task.Kind != "review" {
		t.Fatalf("review task = %+v, %v", res.Task, err)
	}
	_, err = app.W.AdeTask.StartTask(ctx, adewire.StartTaskArgs{TaskID: res.Task.ID})
	if errCode(err) != "E_BAD_REQUEST" || !strings.Contains(err.Error(), "review task") {
		t.Fatalf("StartTask on a review task = %v, want E_BAD_REQUEST", err)
	}
}

// A session starts on a draft row: Kira names the branch from the task title, creates the worktree
// in the legacy layout and opens the session.
func TestStartOnDraftRow(t *testing.T) {
	f := newTaskFixture(t, []fakeagent.Action{{Name: "done"}})
	draft := branchOf(t, board(t, f.app), f.taskID, f.repoID)
	if draft.Name != "" {
		t.Fatalf("row = %+v, want a draft", draft)
	}
	l, err := f.app.W.AdeTask.StartAdHoc(ctx, adewire.StartAdHocArgs{BranchID: draft.ID})
	if err != nil {
		t.Fatalf("StartAdHoc on a draft row: %v", err)
	}
	f.app.OpenLaunch(t, l)
	row := branchOf(t, board(t, f.app), f.taskID, f.repoID)
	if row.ID != draft.ID || row.Name == "" || row.Worktree != l.Cwd {
		t.Fatalf("row = %+v, want the draft named, with its worktree at %s", row, l.Cwd)
	}
	if !strings.Contains(l.Cwd, "kira-space-wts") || !strings.Contains(filepath.Base(l.Cwd), "wt_") {
		t.Fatalf("cwd = %s, want a wt_ folder under the worktrees folder", l.Cwd)
	}
	waitSession(t, f.app, l.SessionID, "stopped")
}
