package adeflow_test

import (
	"context"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitreview"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/ade"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/fakehost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/repocfg"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/repocfg/repocfgtest"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/internal/testx"
)

var ctx = context.Background()

const waitFor = 20 * time.Second

func claude(app *flowharness.App, byRepo map[string][]fakeagent.Action) {
	app.Scenario(fakeagent.Scenario{Claude: byRepo})
}

func importRepo(t *testing.T, app *flowharness.App, dir string) model.CodeRepo {
	t.Helper()
	rec, err := app.W.CodeWorkspace.ImportRepo(ctx, bridge.CodeWorkspaceImportArgs{Path: dir})
	if err != nil {
		t.Fatalf("ImportRepo %s: %v", dir, err)
	}
	return rec
}

// cloneWithMain returns a clone of a fresh bare remote holding one commit on main.
func cloneWithMain(app *flowharness.App, dir string) (*flowharness.Repo, *flowharness.Bare) {
	name := filepath.Base(dir)
	bare := app.NewBare(name + "-remote")
	seed := app.NewRepo(name + "-seed")
	seed.Commit("base", map[string]string{"base.txt": "base\n"})
	bare.PushFrom(seed)
	return bare.Clone(dir), bare
}

// openReviewTarget opens the branch's review window and returns the target it serves.
func openReviewTarget(t *testing.T, app *flowharness.App, branchID string) *adewire.ReviewWindowTarget {
	t.Helper()
	if _, err := app.W.AdeTask.OpenReviewWindow(ctx, bridge.OpenReviewWindowArgs{BranchID: branchID}); err != nil {
		t.Fatal(err)
	}
	rec := app.WindowMgr.Opened[len(app.WindowMgr.Opened)-1]
	tgt, err := app.W.AdeTask.ReviewWindowTarget(ctx, adewire.WindowKeyArgs{WindowKey: rec.Key})
	if err != nil || tgt == nil {
		t.Fatalf("ReviewWindowTarget = %+v, %v", tgt, err)
	}
	return tgt
}

// linkTask starts an app with a git host and one task, and returns an AddLink call on that task.
func linkTask(t *testing.T, title string) (*flowharness.App, adewire.Task, func(text string) adewire.LinkResult) {
	t.Helper()
	app := flowharness.New(t, flowharness.WithGitHost(fakehost.New()), flowharness.WithoutGh())
	task, err := app.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{Title: title})
	if err != nil {
		t.Fatal(err)
	}
	add := func(text string) adewire.LinkResult {
		t.Helper()
		res, err := app.W.AdeTask.AddLink(ctx, adewire.AddLinkArgs{TaskID: task.ID, Text: text})
		if err != nil {
			t.Fatalf("AddLink(%q) = %v", text, err)
		}
		return res
	}
	return app, task, add
}

// holdDir returns a path-maker under a temp dir. Call it before flowharness.New: the dir's
// RemoveAll then runs after the app stops.
func holdDir(t *testing.T) func(name string) string {
	t.Helper()
	dir := t.TempDir()
	return func(n string) string { return filepath.Join(dir, n) }
}

// releaseHolds creates the named hold files at cleanup so held fake-agent runs end. Call it after
// flowharness.New: the release then runs before the app stops.
func releaseHolds(t *testing.T, flag func(string) string, names ...string) {
	t.Helper()
	t.Cleanup(func() {
		for _, n := range names {
			_ = os.WriteFile(flag(n), nil, 0o644)
		}
	})
}

func board(t *testing.T, app *flowharness.App) adewire.Board {
	t.Helper()
	b, err := app.W.AdeTask.Board(ctx)
	if err != nil {
		t.Fatalf("Board: %v", err)
	}
	return b
}

// settledBoard is the first board showing repoID's facts current: a slow repo shows its last facts,
// flagged updating, until the new ones land.
func settledBoard(t *testing.T, app *flowharness.App, repoID string) adewire.Board {
	t.Helper()
	var b adewire.Board
	testx.WaitUntil(t, waitFor, func() bool {
		b = board(t, app)
		st, ok := repoState(b, repoID)
		return ok && !st.Updating
	})
	return b
}

// history is the archived tasks, read apart from the board.
func history(t *testing.T, app *flowharness.App) []adewire.HistoryEntry {
	t.Helper()
	r, err := app.W.AdeTask.History(ctx)
	if err != nil {
		t.Fatalf("History: %v", err)
	}
	return r.History
}

// freshBranch is repoID's board row after a synchronous refresh, so dirtyToken matches disk.
func freshBranch(t *testing.T, app *flowharness.App, taskID, repoID string) adewire.Branch {
	t.Helper()
	if _, err := app.W.AdeTask.Refresh(ctx, adewire.RefreshArgs{CodeRepoIDs: []string{repoID}}); err != nil {
		t.Fatalf("Refresh: %v", err)
	}
	return branchOf(t, board(t, app), taskID, repoID)
}

// settledBranch is the board row once its async rebase check has a result; a row read right after a
// refresh can still say "checking".
func settledBranch(t *testing.T, app *flowharness.App, taskID, repoID string) adewire.Branch {
	t.Helper()
	var br adewire.Branch
	testx.WaitUntil(t, waitFor, func() bool {
		br = branchOf(t, board(t, app), taskID, repoID)
		return br.ConflictCheck == "done"
	})
	return br
}

// archiveConfirmed archives as the dialog's Delete anyway does, sending every dirty worktree's
// token.
func archiveConfirmed(t *testing.T, app *flowharness.App, taskID string) error {
	t.Helper()
	risk, err := app.W.AdeTask.ArchiveRisk(ctx, adewire.TaskArgs{TaskID: taskID})
	if err != nil {
		t.Fatalf("ArchiveRisk: %v", err)
	}
	tokens := map[string]string{}
	for _, r := range risk.Branches {
		if r.DirtyToken != "" {
			tokens[r.BranchID] = r.DirtyToken
		}
	}
	return app.W.AdeTask.ArchiveTask(ctx, adewire.ArchiveTaskArgs{TaskID: taskID, DiscardTokens: tokens})
}

func repoState(b adewire.Board, repoID string) (adewire.RepoState, bool) {
	for _, r := range b.Repos {
		if r.CodeRepoID == repoID {
			return r, true
		}
	}
	return adewire.RepoState{}, false
}

func branchOf(t *testing.T, b adewire.Board, taskID, repoID string) adewire.Branch {
	t.Helper()
	for _, br := range b.Branches {
		if br.TaskID == taskID && br.CodeRepoID == repoID {
			return br
		}
	}
	t.Fatalf("board has no branch of task %s in repo %s", taskID, repoID)
	return adewire.Branch{}
}

func taskOf(t *testing.T, b adewire.Board, taskID string) adewire.Task {
	t.Helper()
	for _, tk := range b.Tasks {
		if tk.ID == taskID {
			return tk
		}
	}
	t.Fatalf("board has no task %s", taskID)
	return adewire.Task{}
}

func createTask(t *testing.T, app *flowharness.App, title string, repoIDs ...string) adewire.Task {
	t.Helper()
	task, err := app.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{Title: title, CodeRepoIDs: repoIDs})
	if err != nil {
		t.Fatalf("CreateTask: %v", err)
	}
	return task
}

// gitOut runs git in dir with the harness environment and returns trimmed stdout.
func gitOut(t *testing.T, dir string, args ...string) string {
	t.Helper()
	cmd := exec.Command("git", args...)
	cmd.Dir = dir
	out, err := cmd.CombinedOutput()
	if err != nil {
		t.Fatalf("git %s in %s: %v\n%s", strings.Join(args, " "), dir, err, out)
	}
	return strings.TrimSpace(string(out))
}

// commitIn writes name and commits it in dir with the real git.
func commitIn(t *testing.T, dir, name string) {
	t.Helper()
	if err := os.WriteFile(filepath.Join(dir, name), []byte(name+"\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	gitOut(t, dir, "add", "-A")
	gitOut(t, dir, "commit", "-q", "-m", "add "+name)
}

// taskFixture is an app with one imported clone "api" and a task on it.
type taskFixture struct {
	app    *flowharness.App
	repo   *flowharness.Repo
	bare   *flowharness.Bare
	repoID string
	taskID string
}

func newTaskFixture(t *testing.T, actions []fakeagent.Action, opts ...flowharness.Opt) *taskFixture {
	t.Helper()
	app := flowharness.New(t, append([]flowharness.Opt{flowharness.WithTrackerGrace(time.Second)}, opts...)...)
	claude(app, map[string][]fakeagent.Action{"*": actions})
	repo, bare := cloneWithMain(app, filepath.Join(app.Work, "api"))
	rec := importRepo(t, app, repo.Dir)
	task := createTask(t, app, "Fix login", rec.ID)
	return &taskFixture{app: app, repo: repo, bare: bare, repoID: rec.ID, taskID: task.ID}
}

// run starts a session on branch and waits until it stops, as a fake agent that exits does.
func (f *taskFixture) run(t *testing.T, branch string) adewire.Launch {
	t.Helper()
	l := f.start(t, branch)
	waitSession(t, f.app, l.SessionID, "stopped")
	return l
}

// start names the task's branch in the repo and opens an ad hoc agent session on it.
func (f *taskFixture) start(t *testing.T, branch string) adewire.Launch {
	t.Helper()
	l := f.app.LaunchAgentOn(t, f.taskID, f.repoID, branch)
	f.app.OpenLaunch(t, l)
	return l
}

func logText(t *testing.T, app *flowharness.App, kind, id string) string {
	t.Helper()
	var sb strings.Builder
	after := 0
	for {
		page, err := app.W.AdeTask.ReadLog(ctx, adewire.ReadLogArgs{Kind: kind, ID: id, AfterSeq: after})
		if err != nil {
			t.Fatalf("ReadLog: %v", err)
		}
		if len(page.Chunks) == 0 {
			return sb.String()
		}
		for _, c := range page.Chunks {
			sb.WriteString(c.Text)
			sb.WriteByte('\n')
		}
		after = page.NextSeq
	}
}

func fakeFile(t *testing.T, app *flowharness.App, name string) string {
	t.Helper()
	raw, err := os.ReadFile(filepath.Join(app.FakeDir, name))
	if err != nil {
		t.Fatalf("fake claude never wrote %s: %v", name, err)
	}
	return string(raw)
}

// setRepoFile edits the repo file of a code repo, creating it when absent.
func setRepoFile(t *testing.T, app *flowharness.App, codeRepoID string, edit func(*repocfg.File)) {
	t.Helper()
	rec, err := app.W.Repos.CodeRepos.Get(codeRepoID)
	if err != nil || rec == nil {
		t.Fatalf("code repo %s: %v", codeRepoID, err)
	}
	repocfgtest.Set(t, app.W.RepoConfig, rec.RepoID, edit)
}

func setPrepare(t *testing.T, app *flowharness.App, repoID, script string) {
	t.Helper()
	setRepoFile(t, app, repoID, func(f *repocfg.File) { f.Worktree = &repocfg.Worktree{PrepareScript: &script} })
}

const rvImplement = "printf 'one\\ntwo\\nthree\\n' > r.txt && git add r.txt && git commit -q -m implement"

func lineRange(n int) gitreview.LineRange { return gitreview.LineRange{Start: n, End: n} }

// gitWorktreeAdd runs Bash's git worktree add; from "" checks out an existing branch.
func gitWorktreeAdd(t *testing.T, repoDir, path, branch, from string) {
	t.Helper()
	if from == "" {
		gitIn(t, repoDir, "worktree", "add", "-q", path, branch)
		return
	}
	gitIn(t, repoDir, "worktree", "add", "-q", "-b", branch, path, from)
}

// bashWorktree adds a worktree for taskID in its task folder the way an agent does in Bash and
// waits for Kira's row.
func bashWorktree(t *testing.T, app *flowharness.App, repoDir, taskID, branch, from string) adewire.Branch {
	t.Helper()
	board(t, app) // opens the repo watcher before the worktree exists
	path := filepath.Join(ade.TaskWorktreeRoot(app.Home, taskID), filepath.Base(repoDir), ids.New(ids.Worktree))
	gitWorktreeAdd(t, repoDir, path, branch, from)
	want, _ := filepath.EvalSymlinks(path)
	var got adewire.Branch
	testx.WaitUntil(t, waitFor, func() bool {
		for _, br := range branchesOf(t, app, taskID) {
			if at, _ := filepath.EvalSymlinks(br.Worktree); br.Name == branch && at == want {
				got = br
				return true
			}
		}
		return false
	})
	return got
}
