package adeflow_test

import (
	"fmt"
	"os"
	"path/filepath"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/agentmcp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/approvals"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/hosts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
)

type hostLinkFixture struct {
	app      *wireapp.App
	repoID   string
	forkTip  string
	xTip     string
	clone    *repo
	authFail bool
}

// pullJSON is a GitHub pull response.
func pullJSON(number int, title, headRef, headOwner, login, mergedAt, sha string) string {
	merged := "null"
	if mergedAt != "" {
		merged = `"` + mergedAt + `"`
	}
	return fmt.Sprintf(`{"number":%d,"title":%q,"html_url":"https://github.com/acme/api/pull/%d","state":"open","draft":false,`+
		`"merged_at":%s,"user":{"login":%q},"head":{"ref":%q,"sha":%q,"repo":{"owner":{"login":%q}}},"base":{"ref":"main"},"updated_at":"2026-03-01T00:00:00Z"}`,
		number, title, number, merged, login, headRef, sha, headOwner)
}

// newHostLinkFixture builds a base repo served at github.com/acme/api over a local ssh stand-in
// running the server side in the hub directory.
func newHostLinkFixture(t *testing.T, authFail bool, extraHosts ...string) *hostLinkFixture {
	t.Helper()
	// A sandbox may rewrite git@github.com: to https via GIT_CONFIG_* and set its own ssh command.
	t.Setenv("GIT_CONFIG_COUNT", "0")
	script := filepath.Join(t.TempDir(), "ssh-standin.sh")
	app := wireapp.New(t, wireapp.WithEnv("GIT_SSH_COMMAND", script))
	hub := filepath.Join(app.Work, "hub")
	base := rig.BareRemote(t, filepath.Join(hub, "acme", "api.git"))

	seed := app.NewRepo("api-seed")
	commitAs := func(email, msg, file string) {
		seed.Write(file, msg+"\n")
		seed.Git("add", "-A")
		seed.Git("commit", "-q", "--author=Dev <"+email+">", "-m", msg)
	}
	commitAs("me@example.com", "base", "base.txt")
	seed.Git("checkout", "-q", "-b", "feat/login", "main")
	commitAs("me@example.com", "login", "login.txt")
	seed.Git("checkout", "-q", "-b", "feat/x", "main")
	commitAs("sara@example.com", "x", "x.txt")
	xTip := seed.Git("rev-parse", "HEAD")
	seed.Git("checkout", "-q", "-b", "fork-main", "main")
	seed.Git("commit", "-q", "--allow-empty", "--author=Sara <sara@example.com>", "-m", "fork change")
	forkTip := seed.Git("rev-parse", "HEAD")
	seed.Git("checkout", "-q", "-b", "fork-spoof", "main")
	seed.Git("commit", "-q", "--allow-empty", "--author=Evil <me@example.com>", "-m", "spoofed author")
	seed.Git("push", "-q", base.Dir, "main", "feat/login", "feat/x", "fork-main:refs/pull/12/head", "fork-spoof:refs/pull/14/head")

	body := fmt.Sprintf("#!/bin/sh\ncd %q && exec sh -c \"git ${2#git-}\"\n", hub)
	if err := os.WriteFile(script, []byte(body), 0o755); err != nil {
		t.Fatal(err)
	}
	clone := base.Clone(filepath.Join(app.Work, "api"))
	clone.Git("remote", "set-url", "origin", "git@github.com:acme/api.git")
	clone.Git("config", "ssh.variant", "simple")
	t.Setenv("GIT_SSH_COMMAND", script)
	clone.Git("config", "user.email", "me@example.com")

	write := func(name, content string) string {
		p := filepath.Join(app.Work, name)
		if err := os.WriteFile(p, []byte(content), 0o644); err != nil {
			t.Fatal(err)
		}
		return p
	}
	authText := "github.com\n  Logged in to github.com account octocat (keyring)\n"
	for _, h := range extraHosts {
		authText += h + "\n  Logged in to " + h + " account octocat (keyring)\n"
	}
	auth := fakeagent.GhRule{Match: "auth status", Emit: write("auth.txt", authText)}
	if authFail {
		auth = fakeagent.GhRule{Match: "auth status", Stderr: "You are not logged in to any GitHub hosts. Run gh auth login to authenticate.", Exit: 1}
	}
	app.Scenario(fakeagent.Scenario{
		Claude: map[string][]fakeagent.Action{"*": {{Name: "done"}}},
		Gh: []fakeagent.GhRule{
			{Match: "--version", Emit: write("version.txt", "gh version 2.42.0 (2024-01-08)\n")},
			auth,
			{Match: "repos/acme/api/issues/7", Emit: write("i7.json", `{"number":7,"title":"Export fails on empty rows","html_url":"https://github.com/acme/api/issues/7"}`)},
			{Match: "repos/acme/api/issues/11", Emit: write("i11.json", `{"number":11,"title":"Fix login","html_url":"https://github.com/acme/api/pull/11","pull_request":{}}`)},
			{Match: "pulls/12/reviews", Emit: write("review.json", "{}")},
			{Match: "issues/12/comments", Emit: write("comment.json", "{}")},
			{Match: "head=acme:feat%2Fx", Emit: write("px-list.json", "["+pullJSON(15, "X change", "feat/x", "acme", "sara", "", xTip)+"]")},
			{Match: "api/pulls/15", Emit: write("p15.json", pullJSON(15, "X change", "feat/x", "acme", "sara", "", xTip))},
			{Match: "api/pulls/11", Emit: write("p11.json", pullJSON(11, "Fix login", "feat/login", "acme", "me", "", "x"))},
			{Match: "api/pulls/12", Emit: write("p12.json", pullJSON(12, "Fork change", "main", "forker", "sara", "", forkTip))},
			{Match: "api/pulls/14", Emit: write("p14.json", pullJSON(14, "Spoof", "main", "evil", "evil", "", "x"))},
			{Match: "api/pulls/13", Emit: write("p13.json", pullJSON(13, "Old", "feat/old", "acme", "me", "2026-02-01T00:00:00Z", "x"))},
			{Match: "api/pulls/99", Stderr: "gh: Not Found (HTTP 404)", Exit: 1},
			{Match: "/pulls?", Emit: write("empty.json", "[]")},
		},
	})
	rec := app.ImportRepo(t, clone.Dir)
	return &hostLinkFixture{app: app, repoID: rec.ID, forkTip: forkTip, xTip: xTip, clone: clone, authFail: authFail}
}

func (f *hostLinkFixture) resolve(t *testing.T, url string) (adewire.HostLinkTarget, error) {
	t.Helper()
	return f.app.W.AdeTask.ResolveHostLink(ctx, adewire.HostLinkArgs{URL: url})
}

// press copies text, presses the hotkey and returns the popup key and its item.
func (f *hostLinkFixture) press(t *testing.T, text string) (string, bridge.CaptureItem) {
	t.Helper()
	f.app.Clipboard.SetText(text)
	f.app.Shortcuts.Fire(t, model.DefaultCaptureHotkey)
	opened := f.app.WindowMgr.Log().OpenedPopups
	key := opened[len(opened)-1]
	item, err := f.app.W.Capture.WindowItem(ctx, bridge.CaptureWindowArgs{WindowKey: key})
	if err != nil || item == nil {
		t.Fatalf("WindowItem = %+v, %v", item, err)
	}
	return key, *item
}

func (f *hostLinkFixture) confirm(t *testing.T, key string, it bridge.CaptureItem) bridge.CaptureResult {
	t.Helper()
	res, err := f.app.W.Capture.Confirm(ctx, bridge.CaptureConfirmArgs{WindowKey: key, ItemID: it.ID, Title: it.Title})
	if err != nil {
		t.Fatalf("Confirm = %v", err)
	}
	return res
}

// hostFixture is a task that runs in the stand-in Docker host, a second local runner whose work
// volume is a temp folder.
type hostFixture struct {
	app    *wireapp.App
	repoID string
	hostID string
	taskID string
}

func newHostFixture(t *testing.T, actions []fakeagent.Action, prepare string) *hostFixture {
	t.Helper()
	app := wireapp.New(t, wireapp.WithHosts(), wireapp.WithTrackerGrace(time.Second))
	claude(app, map[string][]fakeagent.Action{"*": actions})
	repo, _ := app.CloneWithMain(filepath.Join(app.Work, "api"))
	rec := app.ImportRepo(t, repo.Dir)
	if prepare != "" {
		setPrepare(t, app, rec.ID, prepare)
	}
	h, err := app.W.HostsSvc.Add(bridge.HostFieldsArgs{Name: "flow-host", Image: hosts.ImageSpec{Kind: hosts.ImageKiraDev}})
	if err != nil {
		t.Fatal(err)
	}
	task, err := app.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{Title: "Fix login", CodeRepoIDs: []string{rec.ID}, HostID: h.ID})
	if err != nil {
		t.Fatal(err)
	}
	return &hostFixture{app: app, repoID: rec.ID, hostID: h.ID, taskID: task.ID}
}

func (f *hostFixture) branch(t *testing.T) adewire.Branch {
	t.Helper()
	return branchOf(t, board(t, f.app), f.taskID, f.repoID)
}

// worktree is the host path of the task's worktree for branch name.
func (f *hostFixture) worktree(name string) string {
	return filepath.Join(hostWork(f.app), "wt", f.repoID, name)
}

// startAgent opens an interactive agent on a named branch of the host task.
func (f *hostFixture) startAgent(t *testing.T, branch string) adewire.Launch {
	t.Helper()
	l := f.app.LaunchAgentOn(t, f.taskID, f.repoID, branch)
	f.app.OpenLaunch(t, l)
	waitSession(t, f.app, l.SessionID, "running")
	return l
}

// notOnHostText is the named refusal of a feature a host task lacks, with the feature filled in.
func notOnHostText(feature string) string {
	return feature + " does not run in a Docker host yet."
}

type rbFx struct {
	app    *wireapp.App
	repo   *repo
	repoID string
}

// newRbFx is an app with clone "api" holding pushed task branch feat/a with a worktree, and a main
// that moved on.
func newRbFx(t *testing.T, opts ...wireapp.Opt) (*rbFx, adewire.Task, adewire.Branch) {
	t.Helper()
	app := wireapp.New(t, opts...)
	repo, _ := app.CloneWithMain(filepath.Join(app.Work, "api"))
	f := &rbFx{app: app, repo: repo, repoID: app.ImportRepo(t, repo.Dir).ID}
	repo.Git("checkout", "-q", "-b", "feat/a", "main")
	repo.Commit("work a", map[string]string{"a.txt": "a\n"})
	repo.Git("push", "-q", "origin", "feat/a")
	repo.Checkout("main")
	added, err := app.W.AdeTask.AddExistingBranch(ctx, adewire.AddExistingBranchArgs{CodeRepoID: f.repoID, Name: "feat/a"})
	if err != nil {
		t.Fatalf("AddExistingBranch: %v", err)
	}
	f.advanceMain(t, "m1.txt", "m1\n")
	return f, added.Task, branchOf(t, board(t, app), added.Task.ID, f.repoID)
}

func (f *rbFx) advanceMain(t *testing.T, file, body string) {
	t.Helper()
	f.repo.Checkout("main")
	f.repo.Commit("main "+file, map[string]string{file: body})
	f.repo.Git("push", "-q", "origin", "main")
}

// waitBoardBehind waits until the board shows the branch n commits behind.
func (f *rbFx) waitBoardBehind(t *testing.T, taskID string, n int) {
	t.Helper()
	testx.WaitUntil(t, waitFor, func() bool { return f.branch(t, taskID).Behind == n })
}

func (f *rbFx) branch(t *testing.T, taskID string) adewire.Branch {
	t.Helper()
	return branchOf(t, board(t, f.app), taskID, f.repoID)
}

func (f *rbFx) ask(t *testing.T, br adewire.Branch, args adewire.AskArgs) adewire.AskResult {
	t.Helper()
	args.BranchID = br.ID
	if args.Request == "" {
		args.Request = adewire.RequestRebase
	}
	res, err := f.app.W.AdeTask.AskOrchestrator(ctx, args)
	if err != nil {
		t.Fatalf("AskOrchestrator: %v", err)
	}
	return res
}

// startOrchestrator launches the task's orchestrator TUI on br and opens its terminal.
func (f *rbFx) startOrchestrator(t *testing.T, br adewire.Branch) adewire.Launch {
	t.Helper()
	l, err := f.app.W.AdeTask.StartAdHoc(ctx, adewire.StartAdHocArgs{BranchID: br.ID})
	if err != nil {
		t.Fatal(err)
	}
	openLaunch(t, f.app, l)
	waitSession(t, f.app, l.SessionID, "running")
	return l
}

type orFixture struct {
	app  *wireapp.App
	api  string
	orch adewire.Task
}

// newORFixture registers api, workflows orch, flow and manual, and a parent task without repos;
// the fake agent's "tasks" key serves its steps. The task's orchestrator is its TUI launch, which
// the tests stand in for by calling create_task with the orchestrator grant.
func newORFixture(t *testing.T, tasks, api []fakeagent.Action, opts ...wireapp.Opt) *orFixture {
	t.Helper()
	app := wireapp.New(t, opts...)
	claude(app, map[string][]fakeagent.Action{"tasks": tasks, "api": api})
	repo, _ := app.CloneWithMain(filepath.Join(app.Work, "api"))
	rec := app.ImportRepo(t, repo.Dir)
	orch, err := app.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{Title: "Ship login"})
	if err != nil {
		t.Fatalf("CreateTask: %v", err)
	}
	// The approval path is the owner's opt-in; tests of the default turn it back off.
	setAgentRules(t, app, model.AgentPatch{ConfirmTaskCreate: ptr(true)})
	return &orFixture{app: app, api: rec.ID, orch: orch}
}

type spawnOutcome struct {
	res agentmcp.CreateTaskResult
	err error
}

// spawn calls create_task as the parent's orchestrator and returns the pending answer.
func (f *orFixture) spawn(t *testing.T, args agentmcp.CreateTaskArgs) <-chan spawnOutcome {
	t.Helper()
	return spawnTask(t, f.app, testseam.AgentGrantArgs{TaskID: f.orch.ID, Role: agentmcp.RoleOrchestrator, Space: true, Spawn: true}, args)
}

func wantSpawn(t *testing.T, out <-chan spawnOutcome) agentmcp.CreateTaskResult {
	t.Helper()
	o := <-out
	if o.err != nil {
		t.Fatalf("create_task: %v", o.err)
	}
	return o.res
}

// spawnApproved creates one child through an approved request and returns its id.
func (f *orFixture) spawnApproved(t *testing.T, args agentmcp.CreateTaskArgs) string {
	t.Helper()
	out := f.spawn(t, args)
	answerTask(t, f.app, waitTaskItem(t, f.app), true)
	res := wantSpawn(t, out)
	if res.Outcome != "created" || res.TaskID == "" {
		t.Fatalf("create_task = %+v, want created", res)
	}
	return res.TaskID
}

func taskItems(app *wireapp.App) []approvals.Item {
	all, err := app.W.ApprovalsSvc.List()
	if err != nil {
		return nil
	}
	var out []approvals.Item
	for _, it := range all {
		if it.Kind == approvals.KindTaskCreate {
			out = append(out, it)
		}
	}
	return out
}

func waitTaskItem(t *testing.T, app *wireapp.App) approvals.Item {
	t.Helper()
	var got approvals.Item
	testx.WaitUntil(t, waitFor, func() bool {
		items := taskItems(app)
		if len(items) == 1 {
			got = items[0]
		}
		return len(items) == 1
	})
	return got
}

func answerTask(t *testing.T, app *wireapp.App, it approvals.Item, approve bool) {
	t.Helper()
	res, err := app.W.ApprovalsSvc.Answer(approvals.AnswerArgs{IDs: []string{it.ID}, Approve: approve})
	if err != nil || res[0].Error != "" {
		t.Fatalf("answer %s = %+v, %v", it.ID, res, err)
	}
}

// live starts the parent's own TUI session, whose one tool call is agent activity: state.yaml is
// written only for a task with a live agent.
func (f *orFixture) live(t *testing.T) {
	t.Helper()
	if _, err := f.app.W.AdeTask.AddTaskRepo(ctx, adewire.AddTaskRepoArgs{TaskID: f.orch.ID, CodeRepoID: f.api}); err != nil {
		t.Fatal(err)
	}
	l := f.app.LaunchAgentOn(t, f.orch.ID, f.api, "feat/api-orch")
	openLaunch(t, f.app, l)
	waitSession(t, f.app, l.SessionID, "running")
}

func liveActions(t *testing.T) []fakeagent.Action {
	t.Helper()
	hold := filepath.Join(t.TempDir(), "hold")
	t.Cleanup(func() { _ = os.WriteFile(hold, nil, 0o644) })
	return []fakeagent.Action{{
		MCP:      []fakeagent.MCPCall{stateCall("steps.set", map[string]any{"steps": []any{map[string]any{"name": "Seed"}}})},
		WaitFile: hold,
	}}
}

func kinds(evs []adewire.TimelineEvent) []string {
	out := make([]string, len(evs))
	for i, e := range evs {
		out[i] = e.Kind
	}
	return out
}

// repoRow is the state.yaml repos[] entry of the repo nickname.
func repoRow(d map[string]any, repo string) map[string]any {
	repos, _ := d["repos"].([]any)
	for _, r := range repos {
		if row, _ := r.(map[string]any); row["repo"] == repo {
			return row
		}
	}
	return nil
}

// waitRow waits until the repo's state.yaml row satisfies ok, then returns it and the file's rev.
func waitRow(t *testing.T, app *wireapp.App, taskID, repo string, ok func(map[string]any) bool) (map[string]any, int) {
	t.Helper()
	d := stateYAML(t, app, taskID, func(d map[string]any) bool {
		row := repoRow(d, repo)
		return row != nil && ok(row)
	})
	return repoRow(d, repo), revOf(d)
}

func setAgentRules(t *testing.T, app *wireapp.App, p model.AgentPatch) {
	t.Helper()
	if _, err := app.W.Settings.Set(bridge.SettingsSetArgs{Patch: model.SettingsPatch{Agent: &p}}); err != nil {
		t.Fatalf("Settings.Set: %v", err)
	}
}
