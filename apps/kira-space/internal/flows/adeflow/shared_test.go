package adeflow_test

import (
	"context"
	"encoding/json"
	"errors"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"testing"
	"time"

	"go.yaml.in/yaml/v3"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp/fakehost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/gitreview"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/repocfg"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/terminal"
	"github.com/kirathecat/kira-studio/internal/configfs"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/testx"
)

var ctx = context.Background()

const waitFor = 20 * time.Second

// newApp is wireapp.New with this process given the app's environment, so git run by the test
// uses the same home and identity as the app.
func newApp(t *testing.T, opts ...wireapp.Opt) *wireapp.App {
	t.Helper()
	app := wireapp.New(t, opts...)
	for name, value := range app.Env() {
		t.Setenv(name, value)
	}
	return app
}

func claude(app *wireapp.App, byRepo map[string][]fakeagent.Action) {
	app.Scenario(fakeagent.Scenario{Claude: byRepo})
}

func importRepo(t *testing.T, app *wireapp.App, dir string) model.CodeRepo {
	t.Helper()
	rec, err := app.W.CodeWorkspace.ImportRepo(ctx, bridge.CodeWorkspaceImportArgs{Path: dir})
	if err != nil {
		t.Fatalf("ImportRepo %s: %v", dir, err)
	}
	return rec
}

// openReviewTarget opens the branch's review window and returns the target it serves.
func openReviewTarget(t *testing.T, app *wireapp.App, branchID string) *adewire.ReviewWindowTarget {
	t.Helper()
	if _, err := app.W.AdeTask.OpenReviewWindow(ctx, bridge.OpenReviewWindowArgs{BranchID: branchID}); err != nil {
		t.Fatal(err)
	}
	opened := app.WindowMgr.Log().Opened
	rec := opened[len(opened)-1]
	tgt, err := app.W.AdeTask.ReviewWindowTarget(ctx, adewire.WindowKeyArgs{WindowKey: rec.Key})
	if err != nil || tgt == nil {
		t.Fatalf("ReviewWindowTarget = %+v, %v", tgt, err)
	}
	return tgt
}

// linkTask starts an app with a git host and one task, and returns an AddLink call on that task.
func linkTask(t *testing.T, title string) (*wireapp.App, adewire.Task, func(text string) adewire.LinkResult) {
	t.Helper()
	app := newApp(t, wireapp.WithGitHost(fakehost.New()), wireapp.WithoutGh())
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

// holdDir returns a path-maker under a temp dir. Call it before newApp: the dir's RemoveAll then
// runs after the app stops.
func holdDir(t *testing.T) func(name string) string {
	t.Helper()
	dir := t.TempDir()
	return func(n string) string { return filepath.Join(dir, n) }
}

// releaseHolds creates the named hold files at cleanup so held fake-agent runs end. Call it after
// newApp: the release then runs before the app stops.
func releaseHolds(t *testing.T, flag func(string) string, names ...string) {
	t.Helper()
	t.Cleanup(func() {
		for _, n := range names {
			_ = os.WriteFile(flag(n), nil, 0o644)
		}
	})
}

func board(t *testing.T, app *wireapp.App) adewire.Board {
	t.Helper()
	b, err := app.W.AdeTask.Board(ctx)
	if err != nil {
		t.Fatalf("Board: %v", err)
	}
	return b
}

// settledBoard is the first board showing repoID's facts current: a slow repo shows its last facts,
// flagged updating, until the new ones land.
func settledBoard(t *testing.T, app *wireapp.App, repoID string) adewire.Board {
	t.Helper()
	var b adewire.Board
	testx.WaitUntil(t, waitFor, func() bool {
		b = board(t, app)
		st, ok := repoState(b, repoID)
		return ok && !st.Updating
	})
	return b
}

// refresh refreshes every repo and returns once the change request watch it starts has run.
func refresh(t *testing.T, app *wireapp.App) {
	t.Helper()
	if _, err := app.W.AdeTask.Refresh(ctx, adewire.RefreshArgs{}); err != nil {
		t.Fatalf("Refresh: %v", err)
	}
	if err := app.Test.WaitBoard(ctx); err != nil {
		t.Fatalf("WaitBoard: %v", err)
	}
}

// history is the archived tasks, read apart from the board.
func history(t *testing.T, app *wireapp.App) []adewire.HistoryEntry {
	t.Helper()
	r, err := app.W.AdeTask.History(ctx)
	if err != nil {
		t.Fatalf("History: %v", err)
	}
	return r.History
}

// freshBranch is repoID's board row after a synchronous refresh, so dirtyToken matches disk.
func freshBranch(t *testing.T, app *wireapp.App, taskID, repoID string) adewire.Branch {
	t.Helper()
	if _, err := app.W.AdeTask.Refresh(ctx, adewire.RefreshArgs{CodeRepoIDs: []string{repoID}}); err != nil {
		t.Fatalf("Refresh: %v", err)
	}
	return branchOf(t, board(t, app), taskID, repoID)
}

// settledBranch is the board row once its async rebase check has a result; a row read right after a
// refresh can still say "checking".
func settledBranch(t *testing.T, app *wireapp.App, taskID, repoID string) adewire.Branch {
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
func archiveConfirmed(t *testing.T, app *wireapp.App, taskID string) error {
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

func createTask(t *testing.T, app *wireapp.App, title string, repoIDs ...string) adewire.Task {
	t.Helper()
	task, err := app.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{Title: title, CodeRepoIDs: repoIDs})
	if err != nil {
		t.Fatalf("CreateTask: %v", err)
	}
	return task
}

// taskFixture is an app with one imported clone "api" and a task on it.
type taskFixture struct {
	app    *wireapp.App
	repo   *repo
	bare   *bareRepo
	repoID string
	taskID string
}

func newTaskFixture(t *testing.T, actions []fakeagent.Action, opts ...wireapp.Opt) *taskFixture {
	t.Helper()
	app := newApp(t, append([]wireapp.Opt{wireapp.WithTrackerGrace(time.Second)}, opts...)...)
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

// doneFixture runs the task's single step to done, so its worktree exists.
func doneFixture(t *testing.T, branch string) (*taskFixture, adewire.Branch) {
	t.Helper()
	f := newTaskFixture(t, []fakeagent.Action{{Name: "done"}})
	f.run(t, branch)
	return f, branchOf(t, board(t, f.app), f.taskID, f.repoID)
}

func logText(t *testing.T, app *wireapp.App, kind, id string) string {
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

func fakeFile(t *testing.T, app *wireapp.App, name string) string {
	t.Helper()
	raw, err := os.ReadFile(filepath.Join(app.FakeDir, name))
	if err != nil {
		t.Fatalf("fake claude never wrote %s: %v", name, err)
	}
	return string(raw)
}

// paramValues is one param's values in a repo file, written as a text when there is one.
type paramValues []string

func (p *paramValues) UnmarshalJSON(b []byte) error {
	var one string
	if json.Unmarshal(b, &one) == nil {
		*p = paramValues{one}
		return nil
	}
	return json.Unmarshal(b, (*[]string)(p))
}

func (p paramValues) MarshalJSON() ([]byte, error) {
	if len(p) == 1 {
		return json.Marshal(p[0])
	}
	return json.Marshal([]string(p))
}

// scriptRef names a Run-module script a repo file runs.
type scriptRef struct {
	Script string                 `json:"script"`
	Params map[string]paramValues `json:"params,omitempty"`
}

// repoFile is the repo file of a code repo, as the app writes it.
type repoFile struct {
	Path                string         `json:"path"`
	Nickname            string         `json:"nickname,omitempty"`
	IntegrationBranches []string       `json:"integration_branches,omitempty"`
	Environments        []repoEnv      `json:"environments,omitempty"`
	Services            []scriptRef    `json:"services,omitempty"`
	Worktree            *repoWorktree  `json:"worktree,omitempty"`
	Graph               map[string]any `json:"graph,omitempty"`
	Stash               map[string]any `json:"stash,omitempty"`
	Review              map[string]any `json:"review,omitempty"`
	Pull                map[string]any `json:"pull,omitempty"`
	GitHost             map[string]any `json:"git_host,omitempty"`
	Checkout            map[string]any `json:"checkout,omitempty"`
}

type repoEnv struct {
	Name              string     `json:"name"`
	DeployedSHAScript string     `json:"deployed_sha_script,omitempty"`
	DeployedSHARun    *scriptRef `json:"deployed_sha_run,omitempty"`
}

type repoWorktree struct {
	PrepareScript  *string    `json:"prepare_script,omitempty"`
	PrepareRun     *scriptRef `json:"prepare_run,omitempty"`
	PrepareTimeout *string    `json:"prepare_timeout,omitempty"`
	BasePath       *string    `json:"base_path,omitempty"`
}

// setRepoFile edits the repo file of a code repo, creating it when absent.
func setRepoFile(t *testing.T, app *wireapp.App, codeRepoID string, edit func(*repoFile)) {
	t.Helper()
	repos, err := app.W.CodeWorkspace.ListRepos()
	if err != nil {
		t.Fatalf("ListRepos: %v", err)
	}
	var path string
	for _, r := range repos {
		if r.ID == codeRepoID {
			path = r.RepoID
		}
	}
	if path == "" {
		t.Fatalf("code repo %s: not listed", codeRepoID)
	}
	view, err := app.W.RepoConfigSvc.File(repocfg.FileArgs{Path: path})
	if err != nil {
		t.Fatalf("read the repo file of %s: %v", path, err)
	}
	f := repoFile{Path: view.Path}
	args := repocfg.SaveArgs{Path: path, File: view.File}
	if view.File != "" {
		args.BaseHash = view.Hash
		var doc map[string]any
		if err := yaml.Unmarshal([]byte(view.Text), &doc); err != nil {
			t.Fatalf("parse %s: %v", view.File, err)
		}
		raw, err := json.Marshal(doc)
		if err != nil {
			t.Fatal(err)
		}
		if err := json.Unmarshal(raw, &f); err != nil {
			t.Fatalf("decode %s: %v", view.File, err)
		}
	}
	edit(&f)
	text, err := configfs.RenderYAML(f, "")
	if err != nil {
		t.Fatalf("render the repo file: %v", err)
	}
	args.Text = string(text)
	if _, err := app.W.RepoConfigSvc.SaveFile(args); err != nil {
		t.Fatalf("save %s: %v", path, err)
	}
}

func setPrepare(t *testing.T, app *wireapp.App, repoID, script string) {
	t.Helper()
	setRepoFile(t, app, repoID, func(f *repoFile) { f.Worktree = &repoWorktree{PrepareScript: &script} })
}

func setPrepareRun(t *testing.T, app *wireapp.App, repoID string, ref *scriptRef) {
	t.Helper()
	setRepoFile(t, app, repoID, func(f *repoFile) { f.Worktree = &repoWorktree{PrepareRun: ref} })
}

func runRef(script string, params map[string]paramValues) *scriptRef {
	return &scriptRef{Script: script, Params: params}
}

func waitSetup(t *testing.T, f *taskFixture, state string) adewire.Branch {
	t.Helper()
	var br adewire.Branch
	testx.WaitUntil(t, waitFor, func() bool {
		br = branchOf(t, board(t, f.app), f.taskID, f.repoID)
		return br.Setup != nil && br.Setup.State == state
	})
	return br
}

const rvImplement = "printf 'one\\ntwo\\nthree\\n' > r.txt && git add r.txt && git commit -q -m implement"

func lineRange(n int) gitreview.LineRange { return gitreview.LineRange{Start: n, End: n} }

func ptr[T any](v T) *T { return &v }

func mb(b uint64) float64 { return float64(b) / (1 << 20) }

func mustLack(t *testing.T, what, got string, nots ...string) {
	t.Helper()
	for _, n := range nots {
		if strings.Contains(got, n) {
			t.Fatalf("%s has %q:\n%s", what, n, got)
		}
	}
}

// tick waits for the scheduler to sleep on its timer, then moves the clock.
func tick(t *testing.T, clock *wireapp.Clock, d time.Duration) {
	t.Helper()
	if !clock.BlockUntil(1, waitFor) {
		t.Fatal("the scheduler never armed a timer")
	}
	clock.Advance(d)
}

func errCode(err error) string {
	var ie *ipcerr.Error
	if errors.As(err, &ie) {
		return ie.Code
	}
	return ""
}

func errText(err error) string {
	if err == nil {
		return ""
	}
	return err.Error()
}

func wantErr(t *testing.T, err error, want string) {
	t.Helper()
	if err == nil || !strings.Contains(err.Error(), want) {
		t.Fatalf("error = %v, want one saying %q", err, want)
	}
}

// answerLaunches answers, as the window that a launch Kira starts is sent to, every such launch
// from now until the test ends. A nil answer opens the agent terminal; one that blocks is a window
// that never answers.
func answerLaunches(t *testing.T, app *wireapp.App, answer func(adewire.Launch) error) {
	t.Helper()
	var mu sync.Mutex
	ended := false
	fail := func(format string, args ...any) {
		mu.Lock()
		defer mu.Unlock()
		if !ended {
			t.Errorf(format, args...)
		}
	}
	if answer == nil {
		answer = func(l adewire.Launch) error {
			_, err := app.W.Terminal.Open(terminal.OpenArgs{
				TerminalID: l.TerminalID, Cwd: l.Cwd, Cols: 100, Rows: 30, WindowKey: sessionWindow,
				Command: l.Command, LaunchKind: terminal.LaunchKindAgent,
			})
			return err
		}
	}
	done, stopped := make(chan struct{}), make(chan struct{})
	t.Cleanup(func() {
		close(done)
		<-stopped
		mu.Lock()
		ended = true
		mu.Unlock()
	})
	seen := app.Events.Mark()
	go func() {
		defer close(stopped)
		for {
			for _, ev := range app.Events.Since(seen, bridge.ChannelMobileOpenLaunch) {
				seen = ev.Seq + 1
				var e bridge.WindowOpenLaunchEvent
				raw, err := json.Marshal(ev.Data)
				if err == nil {
					err = json.Unmarshal(raw, &e)
				}
				if err != nil {
					fail("launch event: %v", err)
					continue
				}
				go func() {
					reply := bridge.MobileLaunchOpenedArgs{TerminalID: e.Launch.TerminalID}
					if err := answer(e.Launch); err != nil {
						reply.Error = err.Error()
					}
					if err := app.W.Mobile.LaunchOpened(reply); err != nil {
						fail("LaunchOpened %s: %v", reply.TerminalID, err)
					}
				}()
			}
			select {
			case <-done:
				return
			case <-time.After(10 * time.Millisecond):
			}
		}
	}()
}

// hostWork is the work folder of the host stand-in that WithHosts starts.
func hostWork(app *wireapp.App) string { return filepath.Join(app.Root, "host-work") }
