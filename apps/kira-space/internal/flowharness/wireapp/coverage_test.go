package wireapp_test

import (
	"context"
	"encoding/json"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp/fakehost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wirestream"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/githost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/gitreview"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/gitrpc"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
)

func rigGit(t *testing.T, dir string) func(...string) string {
	return func(args ...string) string {
		t.Helper()
		cmd := exec.Command("git", args...)
		cmd.Dir = dir
		out, err := cmd.CombinedOutput()
		if err != nil {
			t.Fatalf("git %v: %v\n%s", args, err, out)
		}
		return strings.TrimSpace(string(out))
	}
}

// forgeRepo clones a repository whose origin is the fake code host, with a branch feat/a, and
// opens it on gs.
func forgeRepo(t *testing.T, app *wireapp.App, gs *wirestream.GitStream) (*wirestream.GitStream, string) {
	t.Helper()
	dir := filepath.Join(app.Work, "forge")
	if _, err := os.Stat(dir); err == nil {
		_, repoID, ok := openRepo(gs, dir)
		if !ok {
			t.Fatal("repo.open failed")
		}
		return gs, repoID
	}
	bare := app.NewBare("forge-remote")
	seed := app.NewRepo("forge-seed")
	seed.Commit("base", map[string]string{"a.txt": "a\nb\n"})
	bare.PushFrom(seed)
	bare.Clone(dir)
	git := rigGit(t, dir)
	git("remote", "set-url", "origin", "https://"+fakehost.Host+"/acme/r.git")
	git("branch", "feat/a")
	_, repoID, ok := openRepo(gs, dir)
	if !ok {
		t.Fatal("repo.open failed")
	}
	return gs, repoID
}

func openRepo(gs *wirestream.GitStream, dir string) (gitrpc.RepoOpenResult, string, bool) {
	var opened gitrpc.RepoOpenResult
	if err := gs.Request("repo.open", gitrpc.RepoOpenParams{Path: dir}, &opened); err != nil || opened.Repo == nil {
		return opened, "", false
	}
	return opened, opened.Repo.RepoID, true
}

// The code host calls no other test of the package makes.
func TestEveryCodeHostCall(t *testing.T) {
	forge := fakehost.New()
	app := wireapp.New(t, wireapp.WithGitHost(forge), wireapp.WithoutGh())
	gs, repoID := forgeRepo(t, app, app.OpenGitStream())
	dir := filepath.Join(app.Work, "forge")
	tip := rigGit(t, dir)("rev-parse", "HEAD")
	link := "https://" + fakehost.Host + "/acme/r/-/merge_requests/7"
	forge.AddChangeRequest(githost.ChangeRequest{
		Number: 7, Title: "Fix", State: "open", HeadRef: "feat/a", HeadOwner: "acme", BaseRef: "main",
		HeadSha: tip, URL: link, ChecksState: "PENDING",
	})
	forge.SetAuthor(7, "alice")
	ask := func(method string, params any) {
		t.Helper()
		var out any
		if err := gs.Request(method, params, &out); err != nil {
			t.Errorf("%s: %v", method, err)
		}
	}
	ask("gitHost.info", gitrpc.GitHostInfoParams{RepoID: repoID})
	ask("branch.resolveChangeRequest", gitrpc.BranchResolveChangeRequestParams{RepoID: repoID, Branch: "feat/a"})
	ask("commit.resolveChangeRequests", gitrpc.CommitResolveChangeRequestsParams{RepoID: repoID, SHA: tip})
	ask("changeRequest.browserUrl", gitrpc.ChangeRequestBrowserUrlParams{RepoID: repoID, Number: 7})
	ask("branch.syncChangeRequests", gitrpc.BranchSyncChangeRequestsParams{RepoID: repoID, Wait: true})
	ask("branch.syncChangeRequests", gitrpc.BranchSyncChangeRequestsParams{RepoID: repoID, Wait: true})
	ask("changeRequest.reviewState", gitrpc.ChangeRequestReviewStateParams{RepoID: repoID, Branch: "feat/a"})
	ask("changeRequest.submitReview", gitrpc.ChangeRequestSubmitReviewParams{RepoID: repoID, Number: 7, Event: "approve", HeadSha: tip})
	ask("changeRequest.comment", gitrpc.ChangeRequestCommentParams{RepoID: repoID, Number: 7, Body: "hi"})
	ask("changeRequest.lineComment", gitrpc.ChangeRequestLineCommentParams{
		RepoID: repoID, Number: 7, Path: "a.txt", Range: gitreview.LineRange{Start: 1, End: 2}, HeadSha: tip, Body: "hm",
	})

	must[bridge.ToolsResult](t)(app.W.GitHost.Tools(ctx, bridge.ToolsArgs{Refresh: true}))
	if err := app.W.GitHost.OpenChangeRequestURL(bridge.OpenChangeRequestURLArgs{URL: link}); err != nil {
		t.Error(err)
	}
	rec := must[model.CodeRepo](t)(app.W.CodeWorkspace.ImportRepo(ctx, bridge.CodeWorkspaceImportArgs{Path: dir}))
	task := must[adewire.Task](t)(app.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{Title: "Review", CodeRepoIDs: []string{rec.ID}}))
	must[adewire.AddExistingBranchResult](t)(app.W.AdeTask.AddExistingBranch(ctx, adewire.AddExistingBranchArgs{
		TaskID: task.ID, CodeRepoID: rec.ID, Name: "feat/a",
	}))
	must[adewire.ChangeRequestsResult](t)(app.W.AdeTask.ChangeRequests(ctx))
	must[adewire.Task](t)(app.W.AdeTask.UpdateTask(ctx, adewire.UpdateTaskArgs{TaskID: task.ID, Patch: adewire.TaskPatch{HostURL: &link}}))
}

// Every method of service Test crosses the wire; an answer that says the option is off is an
// answer too.
func TestEveryTestCall(t *testing.T) {
	app := wireapp.New(t, wireapp.WithHosts(), wireapp.WithProvider("fake"), wireapp.WithClock(effectStart))
	repo := app.NewRepo("calls")
	repo.Commit("init", map[string]string{"a.txt": "a\n"})
	check := func(err error) {
		t.Helper()
		if err != nil && !strings.Contains(err.Error(), "unknown method") {
			t.Log(err)
		} else if err != nil {
			t.Error(err)
		}
	}
	tt := app.Test
	check(tt.ClockAdvance(ctx, testseam.ClockAdvanceArgs{Clock: testseam.ClockScheduler}))
	check(tt.ClockWait(ctx, testseam.ClockWaitArgs{Clock: testseam.ClockScheduler}))
	grant, err := tt.AgentGrant(ctx, testseam.AgentGrantArgs{Space: true, SessionID: "s"})
	check(err)
	if err == nil {
		app.AgentTools(grant)
		check(tt.Release(ctx, testseam.HoldArgs{ID: grant.ID}))
	}
	_, err = tt.SyncTaskFiles(ctx, testseam.SyncTaskFilesArgs{TaskID: "none"})
	check(err)
	_, err = tt.StopCheck(ctx, testseam.SessionArgs{SessionID: "s"})
	check(err)
	_, err = tt.StopAnswer(ctx, testseam.SessionArgs{SessionID: "s"})
	check(err)
	check(tt.AgentEvent(ctx, testseam.AgentEventArgs{TerminalID: "term", Event: "stop"}))
	_, err = tt.AgentAnswer(ctx, testseam.AgentEventArgs{TerminalID: "term", Event: "stop"})
	check(err)
	hooks, err := tt.AgentHooks(ctx, testseam.AgentHooksArgs{})
	check(err)
	if !hooks.Running {
		t.Errorf("agent hooks: %+v", hooks)
	}
	check(tt.FlushAgentHooks(ctx))
	_, err = tt.TrackerState(ctx, testseam.TrackerStateArgs{TerminalID: "term"})
	check(err)
	_, err = tt.TrackerCompose(ctx, testseam.TrackerComposeArgs{TerminalID: "term", Cwd: repo.Dir, Command: "claude"})
	check(err)
	check(tt.TrackerAbort(ctx, testseam.TerminalArgs{TerminalID: "term"}))
	_, err = tt.BoardState(ctx, testseam.BoardStateArgs{})
	check(err)
	check(tt.WaitBoard(ctx))
	_, err = tt.Terminal(ctx, testseam.TerminalArgs{TerminalID: "term"})
	check(err)
	_, err = tt.RunnerHeld(ctx, testseam.RunnerHeldArgs{})
	check(err)
	_, err = tt.Operations(ctx, testseam.OperationsArgs{})
	check(err)
	_, err = tt.CancelOperation(ctx, testseam.CancelOperationArgs{OpID: "none"})
	check(err)
	_, err = tt.StartOperation(ctx, testseam.StartOperationArgs{Kind: "fetch"})
	check(err)
	check(tt.ExecuteWithoutOpID(ctx, testseam.ExecuteWithoutOpIDArgs{ConnectionID: "none", Statements: []string{"select 1"}}))
	check(tt.SetExec(ctx, testseam.SetExecArgs{}))
	check(tt.SetHeldCaps(ctx, testseam.SetHeldCapsArgs{PerResultBytes: 1 << 20, TotalBytes: 1 << 21}))
	_, err = tt.KeepVariable(ctx, testseam.KeepVariableArgs{Name: "kept", Value: json.RawMessage(`"v"`), TTLMs: 60000})
	check(err)
	_, err = tt.WaitMaskReview(ctx, testseam.WaitMaskReviewArgs{})
	check(err)
	held, err := tt.HoldRepoWrite(ctx, testseam.HoldRepoWriteArgs{Dir: repo.Dir})
	check(err)
	check(tt.Release(ctx, held))
	_, err = tt.FollowChecks(ctx, testseam.FollowChecksArgs{Dir: repo.Dir})
	check(err)
	check(tt.CloseGitWindow(ctx, testseam.CloseGitWindowArgs{Key: "none"}))
	_, err = tt.Sandbox(ctx)
	check(err)
	_, err = tt.InjectDenial(ctx, testseam.InjectDenialArgs{RunID: "none", Op: "network", Target: "x.test:1"})
	check(err)
	_, err = tt.FakeAgent(ctx)
	check(err)
	check(tt.HostLink(ctx, testseam.HostLinkArgs{}))
	check(tt.HostStart(ctx, testseam.HostStartArgs{}))
	_, err = tt.HostState(ctx)
	check(err)
	check(tt.HostStop(ctx, testseam.HostStopArgs{HostID: "none"}))
	check(tt.RunnerStopping(ctx))
	_, err = tt.Counts(ctx)
	check(err)
	check(tt.SyncApiFiles(ctx))
	_, err = tt.SeedCollection(ctx, testseam.SeedCollectionArgs{Name: "calls", Binding: wireapp.BindingActive})
	check(err)
	_, err = tt.SeedEnvironment(ctx, testseam.SeedEnvironmentArgs{Name: "calls"})
	check(err)
	write, err := tt.HoldConfigSyncWrite(ctx, testseam.HoldConfigSyncWriteArgs{N: 1})
	check(err)
	// No apply runs, so nothing reaches the hold: the wait ends with the context.
	short, cancel := context.WithTimeout(ctx, 100*time.Millisecond)
	defer cancel()
	if _, err := tt.WaitConfigSyncWrite(short, write); err == nil {
		t.Error("a write was reached without an apply")
	}
	check(tt.Release(ctx, write))
}
