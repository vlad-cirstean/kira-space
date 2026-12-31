package adeflow_test

import (
	"fmt"
	"os"
	"path/filepath"
	"reflect"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/ade"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/fakehost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/githost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/repocfg"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/scriptruns"
	"github.com/kirathecat/kira-studio/internal/scripts"
	"github.com/kirathecat/kira-studio/internal/terminal"
	"github.com/kirathecat/kira-studio/internal/testx"
)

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
func waitRow(t *testing.T, app *flowharness.App, taskID, repo string, ok func(map[string]any) bool) (map[string]any, int) {
	t.Helper()
	d := stateYAML(t, app, taskID, func(d map[string]any) bool {
		row := repoRow(d, repo)
		return row != nil && ok(row)
	})
	return repoRow(d, repo), revOf(d)
}

// settledRev is the rev once the writer had time to render every change made so far.
func settledRev(t *testing.T, app *flowharness.App, taskID string) int {
	t.Helper()
	time.Sleep(time.Second)
	return revOf(stateYAML(t, app, taskID, nil))
}

func is(key string, want any) func(map[string]any) bool {
	return func(row map[string]any) bool { return reflect.DeepEqual(row[key], want) }
}

func prIs(want map[string]any) func(map[string]any) bool {
	return func(row map[string]any) bool {
		pr, _ := row["pr"].(map[string]any)
		if pr == nil {
			return false
		}
		rest := map[string]any{}
		for k, v := range pr {
			if k != "checkedAt" {
				rest[k] = v
			}
		}
		return reflect.DeepEqual(rest, want)
	}
}

func checkedAt(row map[string]any) string {
	pr, _ := row["pr"].(map[string]any)
	return fmt.Sprint(pr["checkedAt"])
}

// The row carries the pull request from the index, and writes only when a shown value changes.
func TestStatePullRequest(t *testing.T) {
	f := newTaskFixture(t, []fakeagent.Action{{Name: "sleep"}}, flowharness.WithGitHost(fakehost.New()), flowharness.WithoutGh())
	app := f.app
	gitOut(t, f.repo.Dir, "remote", "set-url", "origin", "https://forge.test/acme/api.git")
	store := app.W.Repos.GitHostChangeRequests
	if err := store.PutSyncState(tuRepoKey, model.GitHostSyncState{BackfillComplete: true, SchemaVersion: model.GitHostSchemaVersion}); err != nil {
		t.Fatal(err)
	}
	row := model.GitHostChangeRequest{
		Number: 7, HeadRef: itBranch, HeadOwner: "acme", BaseRef: "main", State: "open", Title: "Fix login",
		URL: itPR7, UpdatedAt: 1, SyncedAt: 1_000_000,
	}
	putCR := func(edit func(*model.GitHostChangeRequest)) {
		t.Helper()
		edit(&row)
		row.UpdatedAt++
		if _, err := store.UpsertChangeRequests(tuRepoKey, []model.GitHostChangeRequest{row}); err != nil {
			t.Fatal(err)
		}
		refresh(t, app)
	}
	f.start(t, itBranch)
	waitRow(t, app, f.taskID, "api", func(r map[string]any) bool { return r["prepare"] == "ready" && r["pr"] == nil })

	putCR(func(r *model.GitHostChangeRequest) {
		r.ChecksState, r.ReviewDecision, r.Mergeable = "FAILURE", "CHANGES_REQUESTED", githost.MergeableYes
	})
	open := func(checks, review string, mergeable bool) map[string]any {
		return map[string]any{"number": 7, "state": "open", "url": itPR7, "checks": checks, "review": review, "mergeable": mergeable}
	}
	waitRow(t, app, f.taskID, "api", prIs(open("failed", "changesRequested", true)))
	putCR(func(r *model.GitHostChangeRequest) { r.ChecksState, r.ReviewDecision = "SUCCESS", "APPROVED" })
	got, _ := waitRow(t, app, f.taskID, "api", prIs(open("passed", "approved", true)))
	first := checkedAt(got)

	// Nothing shown changes: no write, whatever the sync time, the title or the comment count say.
	rev := settledRev(t, app, f.taskID)
	putCR(func(r *model.GitHostChangeRequest) {
		n := 3
		r.Title, r.Comments, r.SyncedAt = "Fix login form", &n, 2_000_000
	})
	putCR(func(r *model.GitHostChangeRequest) { r.Mergeable = "" }) // the host recomputes it
	if now := settledRev(t, app, f.taskID); now != rev {
		t.Fatalf("rev %d after changes that show nothing, was %d", now, rev)
	}
	putCR(func(r *model.GitHostChangeRequest) { r.ChecksState = "PENDING" })
	got, _ = waitRow(t, app, f.taskID, "api", prIs(open("pending", "approved", true)))
	if at := checkedAt(got); at == first || at == "<nil>" {
		t.Fatalf("checkedAt = %q after a change, was %q", at, first)
	}
	putCR(func(r *model.GitHostChangeRequest) { r.Mergeable = githost.MergeableConflict })
	waitRow(t, app, f.taskID, "api", prIs(open("pending", "approved", false)))
	putCR(func(r *model.GitHostChangeRequest) { r.State = "merged" })
	waitRow(t, app, f.taskID, "api", prIs(map[string]any{"number": 7, "state": "merged", "url": itPR7}))
}

// Without an index the watcher pass fills the cache, and that alone reaches the file.
func TestStatePullRequestWithoutIndex(t *testing.T) {
	forge := fakehost.New()
	f := newTaskFixture(t, []fakeagent.Action{{Name: "sleep"}}, flowharness.WithGitHost(forge), flowharness.WithoutGh())
	gitOut(t, f.repo.Dir, "remote", "set-url", "origin", "https://forge.test/acme/api.git")
	f.start(t, itBranch)
	waitRow(t, f.app, f.taskID, "api", is("prepare", "ready"))
	forge.AddChangeRequest(githost.ChangeRequest{Number: 9, HeadRef: itBranch, HeadOwner: "acme", BaseRef: "main", State: "open", Title: "Fix login", URL: itPR7})
	refresh(t, f.app)
	got, _ := waitRow(t, f.app, f.taskID, "api", prIs(map[string]any{"number": 9, "state": "open", "url": itPR7}))
	if checkedAt(got) == "<nil>" {
		t.Fatalf("pr = %+v, want checkedAt", got["pr"])
	}
}

// Conflicts, base, merged, delivery and worktree errors follow git.
func TestStateBranchAndDelivery(t *testing.T) {
	gate := filepath.Join(t.TempDir(), "prepare")
	f := newRemoveFixture(t, []fakeagent.Action{
		{Name: "sleep", WaitBefore: gate, MCP: []fakeagent.MCPCall{stateCall("worktree.prepare", map[string]any{"repo": "web"})}},
	})
	app, repo, task := f.app, f.repo, f.task.ID
	gitOut(t, repo.Dir, "push", "-q", "origin", "main:develop")
	shaFile := filepath.Join(t.TempDir(), "sha")
	setRepoFile(t, app, f.api, func(rf *repocfg.File) {
		rf.IntegrationBranches = []string{"develop"}
		rf.Environments = []repocfg.Environment{{Name: "staging", DeployedSHAScript: "cat " + shaFile}}
	})
	f.start(t, "feat/state")
	row, _ := waitRow(t, app, task, "api", is("prepare", "ready"))
	wt, _ := row["worktree"].(string)
	for _, key := range []string{"merged", "conflictsIfRebased", "integration", "pr", "services"} {
		if row[key] != nil {
			t.Fatalf("new row has %s = %v", key, row[key])
		}
	}
	update := func() {
		t.Helper()
		gitOut(t, wt, "fetch", "-q", "origin")
		refresh(t, app)
	}
	commitFiles := func(dir, text string, n int) {
		t.Helper()
		for i := range n {
			if err := os.WriteFile(filepath.Join(dir, fmt.Sprintf("c%02d.txt", i)), []byte(text), 0o644); err != nil {
				t.Fatal(err)
			}
		}
		gitOut(t, dir, "add", "-A")
		gitOut(t, dir, "commit", "-q", "-m", text)
	}

	// Delivery: in develop, then behind the branch.
	commitIn(t, wt, "one.txt")
	gitOut(t, wt, "push", "-q", "origin", "HEAD:develop")
	if err := os.WriteFile(shaFile, []byte(gitOut(t, wt, "rev-parse", "HEAD")+"\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	update()
	waitRow(t, app, task, "api", is("integration", []any{map[string]any{"target": "develop", "status": "merged"}}))
	waitRow(t, app, task, "api", is("deployments", []any{map[string]any{"env": "staging", "status": "deployed"}}))
	commitIn(t, wt, "two.txt")
	update()
	waitRow(t, app, task, "api", is("integration", []any{map[string]any{"target": "develop", "status": "stale"}}))
	waitRow(t, app, task, "api", is("deployments", []any{map[string]any{"env": "staging", "status": "stale"}}))
	if err := os.WriteFile(shaFile, []byte("nothing\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	update()
	waitRow(t, app, task, "api", func(r map[string]any) bool {
		envs, _ := r["deployments"].([]any)
		if len(envs) != 1 {
			return false
		}
		d, _ := envs[0].(map[string]any)
		return d["status"] == "unknown" && d["error"] != nil
	})

	// The base moves into conflict: 25 paths, 20 listed.
	commitFiles(wt, "mine\n", 25)
	commitFiles(repo.Dir, "theirs\n", 25)
	gitOut(t, repo.Dir, "push", "-q", "origin", "main")
	update()
	conflicted, _ := waitRow(t, app, task, "api", is("conflictsMore", 5))
	paths, _ := conflicted["conflictsIfRebased"].([]any)
	if len(paths) != 20 || paths[0] != "c00.txt" || paths[19] != "c19.txt" {
		t.Fatalf("conflictsIfRebased = %v", paths)
	}
	// A commit that keeps the list: the check runs again and nothing is written for it.
	rev := settledRev(t, app, task)
	commitIn(t, wt, "three.txt")
	update()
	if now := settledRev(t, app, task); now != rev {
		t.Fatalf("rev %d after a commit that keeps the conflicts, was %d", now, rev)
	}
	gitOut(t, wt, "merge", "-q", "-X", "ours", "-m", "take main", "origin/main")
	update()
	waitRow(t, app, task, "api", is("conflictsIfRebased", nil))

	// Merged to main.
	gitOut(t, wt, "push", "-q", "origin", "HEAD:main")
	update()
	waitRow(t, app, task, "api", func(r map[string]any) bool { return r["merged"] == true && r["conflictsIfRebased"] == nil })

	// A create that fails shows in the note, before the prepare text.
	root := ade.TaskWorktreeRoot(app.Home, task)
	if err := os.MkdirAll(root, 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(root, "web"), nil, 0o644); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(gate, nil, 0o644); err != nil {
		t.Fatal(err)
	}
	waitRow(t, app, task, "web", func(r map[string]any) bool {
		note, _ := r["note"].(string)
		return strings.HasPrefix(note, "worktree: ") && strings.HasSuffix(note, "; call state worktree.prepare before running code")
	})
}

// An agent-made branch reports its inferred, then missing base, and its removal while busy.
func TestStateBaseAndMissingBranch(t *testing.T) {
	f := newRemoveFixture(t, []fakeagent.Action{{Name: "sleep"}})
	app, task := f.app, f.task.ID
	f.webRepo.Git("branch", "release")
	made := bashWorktree(t, app, f.webRepo.Dir, task, "feat/agent", "release")
	// The session makes the row busy, so losing its branch leaves it on the task.
	l, err := app.W.AdeTask.StartAdHoc(ctx, adewire.StartAdHocArgs{BranchID: made.ID})
	if err != nil {
		t.Fatal(err)
	}
	app.OpenLaunch(t, l)
	waitSession(t, app, l.SessionID, "running")
	waitRow(t, app, task, "web", is("baseState", "inferred"))
	f.webRepo.Git("branch", "-D", "release")
	refresh(t, app)
	waitRow(t, app, task, "web", is("baseState", "missing"))

	if err := os.RemoveAll(made.Worktree); err != nil {
		t.Fatal(err)
	}
	f.webRepo.Git("worktree", "prune")
	f.webRepo.Git("branch", "-D", "feat/agent")
	refresh(t, app)
	waitRow(t, app, task, "web", is("branchMissing", true))
}

// Each declared service is on every row of its repo and follows its runs with no other change.
func TestStateServices(t *testing.T) {
	f := newAutoFixture(t)
	claude(f.app, map[string][]fakeagent.Action{"*": {{Name: "sleep"}}})
	db := f.script(t, scripts.CustomScriptFields{Name: "Dev DB", Command: `echo "db up"; read x`})
	declare := func(rf *repocfg.File) { rf.Services = []model.ScriptRef{{Script: "Dev DB"}} }
	setRepoFile(t, f.app, f.api, declare)
	setRepoFile(t, f.app, f.web, declare)
	l, err := f.app.W.AdeTask.StartAdHoc(ctx, adewire.StartAdHocArgs{BranchID: f.apiBr.ID})
	if err != nil {
		t.Fatalf("StartAdHoc: %v", err)
	}
	f.app.OpenLaunch(t, l)
	both := func(state string) {
		t.Helper()
		want := []any{map[string]any{"script": "Dev DB", "state": state}}
		waitRow(t, f.app, f.task, "api", is("services", want))
		waitRow(t, f.app, f.task, "web", is("services", want))
	}
	both("stopped")
	run := startInTerminal(t, f, db, scriptruns.RunArgs{ScriptID: db.ID}, "w-db", "t-db")
	both("running")
	if err := f.app.W.Terminal.Close(terminal.CloseArgs{TerminalID: "t-db"}); err != nil {
		t.Fatal(err)
	}
	testx.WaitUntil(t, waitFor, func() bool {
		return serviceOf(t, requiredServices(t, f, f.task), "Dev DB", "").RunID != run.ID
	})
	both("stopped")
}
