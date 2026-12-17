package adeflow_test

import (
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/ade"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/repocfg"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/approvals"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// Network git in exec and branch bookkeeping in state.

// gateFixture is gitFixture plus a second repo (web) and an origin for api.
type gateFixture struct {
	*gitFixture
	web     string
	webRepo *flowharness.Repo
	bare    *flowharness.Bare
}

func newGateFixture(t *testing.T) *gateFixture {
	t.Helper()
	app := flowharness.New(t)
	repo, bare := cloneWithMain(app, filepath.Join(app.Work, "api"))
	webRepo, _ := cloneWithMain(app, filepath.Join(app.Work, "web"))
	api, web := importRepo(t, app, repo.Dir), importRepo(t, app, webRepo.Dir)
	task := createTask(t, app, "Fix login", api.ID)
	f := &gitFixture{app: app, repo: repo, api: api.ID, task: task}
	f.sess = grantGit(t, app, "git-session", task.ID, repo.Dir)
	return &gateFixture{gitFixture: f, web: web.ID, webRepo: webRepo, bare: bare}
}

func (f *gitFixture) rows(t *testing.T) map[string]adewire.Branch {
	t.Helper()
	out := map[string]adewire.Branch{}
	for _, br := range board(t, f.app).Branches {
		if br.TaskID == f.task.ID && br.Name != "" {
			out[br.Name] = br
		}
	}
	return out
}

func (f *gitFixture) noApprovalItems(t *testing.T) {
	t.Helper()
	items, err := f.app.W.ApprovalsSvc.List()
	if err != nil {
		t.Fatal(err)
	}
	if len(items) != 0 {
		t.Fatalf("approval items = %d, want none", len(items))
	}
}

func TestGitExecGate(t *testing.T) {
	f := newGateFixture(t)
	f.repo.Branch("feat/existing", "main")
	f.repo.Git("push", "-q", "origin", "main")

	var wt1 string
	t.Run("worktree.add runs unasked and adds no approval item", func(t *testing.T) {
		root := ade.TaskWorktreeRoot(f.app.Home, f.task.ID)
		if _, err := os.Stat(root); err != nil {
			t.Fatalf("task worktree folder after CreateTask: %v", err)
		}
		wt1 = f.addWorktree(t, "feat/one", "main")
		if got := filepath.Dir(filepath.Dir(wt1)); got != root {
			t.Fatalf("worktree %s is not under the task folder %s", wt1, root)
		}
		f.noApprovalItems(t)
	})

	t.Run("second worktree.add on the same branch is refused by git and leaves the row", func(t *testing.T) {
		before := f.rows(t)
		_, err := f.app.W.AdeBoard.AddWorktree(ctx, f.call(), agentmcp.AddWorktreeArgs{Repo: "api", Branch: "feat/one"})
		if err == nil || !strings.Contains(err.Error(), "exit 128") {
			t.Fatalf("err = %v, want git to refuse a branch checked out elsewhere", err)
		}
		if after := f.rows(t); len(after) != len(before) || after["feat/one"].ID != before["feat/one"].ID {
			t.Fatalf("rows = %v, want %v", after, before)
		}
	})

	t.Run("worktree.add of an existing branch", func(t *testing.T) {
		path := f.addWorktree(t, "feat/existing", "")
		if row := f.rows(t)["feat/existing"]; row.Worktree != path || row.Origin != "agent" {
			t.Fatalf("row = %+v, want agent row at %s", row, path)
		}
	})

	t.Run("worktree.add at a custom path is adopted", func(t *testing.T) {
		custom := filepath.Join(f.app.Work, "custom-wt")
		res, err := f.app.W.AdeBoard.AddWorktree(ctx, f.call(), agentmcp.AddWorktreeArgs{Repo: "api", Branch: "feat/custom", Base: "main", Path: custom})
		if err != nil {
			t.Fatal(err)
		}
		if row := f.rows(t)["feat/custom"]; res.Worktree != custom || row.Worktree != custom || row.Origin != "agent" {
			t.Fatalf("row = %+v (worktree %s), want an agent row at %s", row, res.Worktree, custom)
		}
		sw, err := f.app.W.AdeBoard.SwitchBranch(ctx, f.call(), agentmcp.SwitchBranchArgs{Worktree: custom, Branch: "feat/custom-2", Base: "main"})
		if err != nil {
			t.Fatal(err)
		}
		if row := f.rows(t)["feat/custom-2"]; row.Worktree != custom {
			t.Fatalf("rows = %v, notes %v, want the row re-pointed to feat/custom-2 at %s", f.rows(t), sw.Notes, custom)
		}
	})

	t.Run("an undeclared repo is declared on first git use", func(t *testing.T) {
		docsRepo, _ := cloneWithMain(f.app, filepath.Join(f.app.Work, "docs"))
		docs := importRepo(t, f.app, docsRepo.Dir)
		hasRow := func(repoID string) bool {
			for _, br := range board(t, f.app).Branches {
				if br.TaskID == f.task.ID && br.CodeRepoID == repoID {
					return true
				}
			}
			return false
		}
		out := f.mustGit(t, "git -C "+docsRepo.Dir+" fetch origin")
		if !strings.Contains(out, "is now on this task") || !hasRow(docs.ID) {
			t.Fatalf("fetch in an undeclared repo = %s, want the repo declared with a note", out)
		}
		args := agentmcp.AddWorktreeArgs{Repo: "web", Branch: "feat/web", Base: "main"}
		if hasRow(f.web) {
			t.Fatal("web is on the task before its first use")
		}
		res, err := f.app.W.AdeBoard.AddWorktree(ctx, f.call(), args)
		if err != nil {
			t.Fatal(err)
		}
		if !strings.Contains(strings.Join(res.Notes, " "), "is now on this task") {
			t.Fatalf("notes = %v, want the declare note", res.Notes)
		}
		if row := f.rows(t)["feat/web"]; row.CodeRepoID != f.web || row.Worktree != res.Worktree {
			t.Fatalf("row = %+v, want web row at %s", row, res.Worktree)
		}
	})

	t.Run("local and bookkeeping git is refused in exec and never asks", func(t *testing.T) {
		for c, want := range map[string]string{
			"reset --hard HEAD~1":            "is local",
			"commit --amend -m x":            "is local",
			"branch -D feat/one":             "is local",
			"worktree remove " + wt1:         "state worktree.add",
			"switch main":                    "state worktree.add",
			"config --get remote.origin.url": "Nothing ran",
		} {
			out, bad := f.git(t, "git -C "+wt1+" "+c)
			if !bad || !strings.Contains(out, want) || !strings.Contains(out, "Nothing ran") {
				t.Fatalf("%s = %q (error %v), want a refusal with %q", c, out, bad, want)
			}
		}
		f.noApprovalItems(t)
	})

	t.Run("an owner rule makes a push --delete ask and a denial runs nothing", func(t *testing.T) {
		f.askOnPush(t)
		f.repo.Git("push", "-q", "origin", "feat/existing")
		out, bad := f.ask(t, "git -C "+f.repo.Dir+" push origin --delete feat/existing", "", false)
		if !bad {
			t.Fatalf("denied push --delete = %s, want an error", out)
		}
		if got := f.bare.Git("branch", "--list", "feat/existing"); !strings.Contains(got, "feat/existing") {
			t.Fatalf("remote branch feat/existing is gone after a denial")
		}
	})

	t.Run("main is reserved", func(t *testing.T) {
		_, err := f.app.W.AdeBoard.RenameBranch(ctx, f.call(), agentmcp.RenameBranchArgs{Branch: "feat/one", Name: "main"})
		if err == nil || !strings.Contains(err.Error(), "main") {
			t.Fatalf("rename to main = %v, want a refusal", err)
		}
		if f.rows(t)["feat/one"].ID == "" {
			t.Fatal("row feat/one lost")
		}
	})

	t.Run("branch.rename keeps the upstream the way git does and push carries it to the remote", func(t *testing.T) {
		if out, bad := f.git(t, "git -C "+wt1+" push -u origin feat/one:feat/one"); bad {
			t.Fatalf("push = %s", out)
		}
		if _, err := f.app.W.AdeBoard.RenameBranch(ctx, f.call(), agentmcp.RenameBranchArgs{Branch: "feat/one", Name: "feat/one-renamed"}); err != nil {
			t.Fatal(err)
		}
		if row := f.rows(t)["feat/one-renamed"]; row.ID == "" {
			t.Fatalf("rows = %v, want feat/one-renamed", f.rows(t))
		}
		if up := gitIn(t, wt1, "rev-parse", "--abbrev-ref", "feat/one-renamed@{upstream}"); up != "origin/feat/one" {
			t.Fatalf("upstream = %q, want origin/feat/one kept", up)
		}
		if out, bad := f.git(t, "git -C "+wt1+" push origin feat/one-renamed:feat/one-renamed"); bad {
			t.Fatalf("push renamed = %s", out)
		}
		if out, _ := f.git(t, "git -C "+wt1+" push origin --delete feat/one"); strings.Contains(out, "refused") {
			t.Fatalf("push --delete = %s", out)
		}
		if got := f.bare.Git("branch", "--list"); strings.Contains(got, "feat/one\n") || !strings.Contains(got, "feat/one-renamed") {
			t.Fatalf("remote branches = %q, want only feat/one-renamed", got)
		}
	})

	t.Run("a branch on another task runs with a note", func(t *testing.T) {
		other := createTask(t, f.app, "Other", f.api)
		f.repo.Branch("feat/theirs", "main")
		f.repo.Git("push", "-q", "origin", "feat/theirs")
		oc := agentmcp.SpaceCall{TaskID: other.ID}
		if _, err := f.app.W.AdeBoard.AddWorktree(ctx, oc, agentmcp.AddWorktreeArgs{Repo: "api", Branch: "feat/theirs"}); err != nil {
			t.Fatalf("other task worktree add: %v", err)
		}
		// git's own refusal: the branch is checked out in the other task's worktree.
		if _, err := f.app.W.AdeBoard.AddWorktree(ctx, f.call(), agentmcp.AddWorktreeArgs{Repo: "api", Branch: "feat/theirs"}); err == nil || !strings.Contains(err.Error(), "exit 128") {
			t.Fatalf("worktree.add of theirs = %v, want git's refusal", err)
		}
		if _, err := f.app.W.AdeBoard.RenameBranch(ctx, f.call(), agentmcp.RenameBranchArgs{Branch: "feat/theirs", Name: "feat/mine"}); err == nil {
			t.Fatal("rename of a branch that is not on this task ran")
		}
		text, bad := f.git(t, "git -C "+f.repo.Dir+" push origin --delete feat/theirs")
		if bad || !strings.Contains(text, `is also on task \"Other\"`) || strings.Contains(text, "Nothing ran") {
			t.Fatalf("push --delete feat/theirs = %q (error %v), want it to run with a note", text, bad)
		}
		if got := f.bare.Git("branch", "--list", "feat/theirs"); got != "" {
			t.Fatalf("remote branches = %q, want feat/theirs deleted", got)
		}
	})

	t.Run("a branch no task owns is deleted from the remote without a note", func(t *testing.T) {
		f.repo.Branch("feat/colleague", "main")
		f.repo.Git("push", "-q", "-u", "origin", "feat/colleague")
		text, bad := f.git(t, "git -C "+f.repo.Dir+" push origin --delete feat/colleague")
		if bad || strings.Contains(text, "note:") {
			t.Fatalf("push --delete feat/colleague = %q (error %v), want it to run without a note", text, bad)
		}
		if got := f.bare.Git("branch", "--list", "feat/colleague"); got != "" {
			t.Fatalf("remote branches = %q, want feat/colleague deleted", got)
		}
	})

	t.Run("reserved branches pass through with a note", func(t *testing.T) {
		setRepoFile(t, f.app, f.api, func(rf *repocfg.File) { rf.IntegrationBranches = []string{"develop"} })
		for c, want := range map[string]string{
			"push origin --delete main":            "main branch",
			"push origin --delete develop":         "integration branch",
			"push origin --delete refs/heads/main": "main branch",
			"push origin --delete heads/develop":   "integration branch",
		} {
			text, bad := f.git(t, "git -C "+f.repo.Dir+" "+c)
			if bad || !strings.Contains(text, want) || strings.Contains(text, "Nothing ran") {
				t.Fatalf("%s = %q (error %v), want it to run with a %q note", c, text, bad, want)
			}
		}
	})

	t.Run("concurrent worktree adds serialize", func(t *testing.T) {
		var wg sync.WaitGroup
		paths := make([]string, 6)
		for i := range paths {
			wg.Add(1)
			go func() {
				defer wg.Done()
				paths[i] = f.addWorktree(t, fmt.Sprintf("feat/par-%d", i), "main")
			}()
		}
		wg.Wait()
		rows := f.rows(t)
		for i, p := range paths {
			if rows[fmt.Sprintf("feat/par-%d", i)].Worktree != p {
				t.Fatalf("row feat/par-%d = %+v, want worktree %s", i, rows[fmt.Sprintf("feat/par-%d", i)], p)
			}
		}
	})
}

func TestStateWorktreeTwenty(t *testing.T) {
	f := newGateFixture(t)
	root := ade.TaskWorktreeRoot(f.app.Home, f.task.ID)
	for i := range 20 {
		if wt := f.addWorktree(t, fmt.Sprintf("feat/n-%d", i), "main"); filepath.Dir(filepath.Dir(wt)) != root {
			t.Fatalf("worktree %s is not under the task folder %s", wt, root)
		}
	}
	if n := len(f.rows(t)); n != 20 {
		t.Fatalf("rows = %d, want 20", n)
	}
}

func TestStateWorktreeWaitsForSetup(t *testing.T) {
	f := newGateFixture(t)
	setPrepare(t, f.app, f.api, "echo prepared > prepared.txt")
	res, err := f.app.W.AdeBoard.AddWorktree(ctx, f.call(), agentmcp.AddWorktreeArgs{Repo: "api", Branch: "feat/prep", Base: "main"})
	if err != nil {
		t.Fatal(err)
	}
	if !strings.Contains(strings.Join(res.Notes, " "), "ready") {
		t.Fatalf("notes = %v, want worktree ready", res.Notes)
	}
	if _, err := os.Stat(filepath.Join(res.Worktree, "prepared.txt")); err != nil {
		t.Fatalf("prepare script did not run: %v", err)
	}
	if row := f.rows(t)["feat/prep"]; row.Setup == nil || row.Setup.State != "ready" {
		t.Fatalf("setup = %+v, want ready", row.Setup)
	}
}

func TestStateWorktreeDraftBaseWins(t *testing.T) {
	f := newGateFixture(t)
	f.repo.Branch("feat/draft-base", "main")
	f.repo.Branch("feat/start", "main")
	draft := branchOf(t, board(t, f.app), f.task.ID, f.api)
	if err := f.app.W.AdeTask.SetBranchBase(ctx, adewire.SetBranchBaseArgs{BranchID: draft.ID, Base: adewire.BaseChoice{Ref: "feat/draft-base"}}); err != nil {
		t.Fatalf("SetBranchBase: %v", err)
	}
	f.addWorktree(t, "feat/named", "feat/start")
	row := f.rows(t)["feat/named"]
	if row.ID != draft.ID || row.Base != "feat/draft-base" {
		t.Fatalf("row = %s on %q, want draft %s on feat/draft-base", row.ID, row.Base, draft.ID)
	}
}

// branch.switch goes where git lets it: git's own refusals stand, the repo's reserved names pass
// with a note.
func TestStateSwitchNotes(t *testing.T) {
	f := newGateFixture(t)
	f.repo.Branch("feat/free", "main")
	f.repo.Branch("feat/taken", "main")
	f.repo.Branch("develop", "main")
	setRepoFile(t, f.app, f.api, func(rf *repocfg.File) { rf.IntegrationBranches = []string{"develop"} })
	path := f.addWorktree(t, "feat/own", "main")
	other := createTask(t, f.app, "Other", f.api)
	if _, err := f.app.W.AdeBoard.AddWorktree(ctx, agentmcp.SpaceCall{TaskID: other.ID}, agentmcp.AddWorktreeArgs{Repo: "api", Branch: "feat/taken"}); err != nil {
		t.Fatalf("other task adds feat/taken: %v", err)
	}
	for _, branch := range []string{"main", "feat/taken"} {
		_, err := f.app.W.AdeBoard.SwitchBranch(ctx, f.call(), agentmcp.SwitchBranchArgs{Worktree: path, Branch: branch})
		if err == nil || !strings.Contains(err.Error(), "exit 128") {
			t.Fatalf("switch %s = %v, want git's own refusal", branch, err)
		}
	}
	res, err := f.app.W.AdeBoard.SwitchBranch(ctx, f.call(), agentmcp.SwitchBranchArgs{Worktree: path, Branch: "develop"})
	if err != nil || !strings.Contains(strings.Join(res.Notes, " "), "integration branch") {
		t.Fatalf("switch develop = %+v, %v, want it to run with the integration note", res, err)
	}
	if _, err := f.app.W.AdeBoard.SwitchBranch(ctx, f.call(), agentmcp.SwitchBranchArgs{Worktree: path, Branch: "feat/free"}); err != nil {
		t.Fatal(err)
	}
	if row := f.rows(t)["feat/free"]; row.Worktree != path {
		t.Fatalf("rows = %v, want feat/free at %s", f.rows(t), path)
	}
}

func TestStateMultiWorktree(t *testing.T) {
	f := newGateFixture(t)
	a, b := f.addWorktree(t, "feat/a", "main"), f.addWorktree(t, "feat/b", "main")
	if rows := f.rows(t); len(rows) != 2 || rows["feat/a"].Worktree != a || rows["feat/b"].Worktree != b {
		t.Fatalf("rows = %v, want feat/a and feat/b in their folders", rows)
	}
	if _, err := f.app.W.AdeBoard.RemoveWorktree(ctx, f.call(), agentmcp.RemoveWorktreeArgs{Repo: "api", Branch: "feat/a"}); err != nil {
		t.Fatal(err)
	}
	if _, err := os.Stat(a); !os.IsNotExist(err) {
		t.Fatalf("worktree %s still exists", a)
	}
	if rows := f.rows(t); rows["feat/b"].Worktree != b {
		t.Fatalf("rows = %v, want feat/b untouched", rows)
	}
}

func TestGitExecApprovalItem(t *testing.T) {
	f := newGateFixture(t)
	f.repo.Branch("feat/p", "main")
	f.repo.Git("push", "-q", "origin", "feat/p")
	f.addWorktree(t, "feat/p", "")
	f.askOnPush(t)
	ch := callTool(f.sess, "exec", map[string]any{"command": "git -C " + f.repo.Dir + " push origin --delete feat/p", "intent": "x", "effect": "destructive"})
	var it approvals.Item
	testx.WaitUntil(t, waitFor, func() bool {
		items, _ := f.app.W.ApprovalsSvc.List()
		for _, i := range items {
			if i.Kind == approvals.KindExecRun {
				it = i
				return true
			}
		}
		return false
	})
	if it.Target.Kind != "git" || it.Target.Name != "api" {
		t.Fatalf("target = %+v, want git api", it.Target)
	}
	// Contract approvals-space: tests/ui/approvals.spec.ts, network-offline.spec.ts and
	// toast-placement.spec.ts render the item and answer it.
	mask := flowharness.Mask("id", "requestId", "expiresAtMs", "createdAt", "expiresAt", "startedAt", "durationMs")
	f.app.Contract(t, "approvals-space", "ApprovalsService.List", []approvals.Item{it}, mask)
	f.app.Contract(t, "approvals-space", "args:ApprovalsService.Answer", approvals.AnswerArgs{IDs: []string{it.ID}, Approve: true}, mask)
	answerItem(t, f.app, it, true)
	await(t, ch)
}

// A non-empty confirm raises the card on an allowed git command, as on every exec path.
func TestGitExecConfirmAsks(t *testing.T) {
	f := newGateFixture(t)
	ch := callTool(f.sess, "exec", map[string]any{"command": "git -C " + f.repo.Dir + " fetch origin", "intent": "flow test", "effect": "write", "confirm": "refreshes remote branches"})
	var it approvals.Item
	testx.WaitUntil(t, waitFor, func() bool {
		items, _ := f.app.W.ApprovalsSvc.List()
		for _, i := range items {
			if i.Kind == approvals.KindExecRun {
				it = i
				return true
			}
		}
		return false
	})
	answerItem(t, f.app, it, false)
	if res := await(t, ch); !res.IsError {
		t.Fatalf("denied confirm card still ran: %s", resultText(res))
	}
	f.mustGit(t, "git -C "+f.repo.Dir+" fetch origin")
}

// `> FILE` writes git's stdout as every exec path does; a failed write is an error.
func TestGitExecRedirect(t *testing.T) {
	f := newGateFixture(t)
	redirect := func(target string) (string, bool) {
		res := await(t, callTool(f.sess, "exec", map[string]any{"command": "git -C " + f.repo.Dir + " ls-remote origin > " + target, "intent": "flow test", "effect": "write"}))
		return resultText(res), res.IsError
	}
	out, bad := redirect("log.txt")
	got, err := os.ReadFile(filepath.Join(f.repo.Dir, "log.txt"))
	if bad || err != nil || len(got) == 0 {
		t.Fatalf("git > file = %q (error %v), file %q (%v), want the listing in the file", out, bad, got, err)
	}
	if hash, _, _ := strings.Cut(string(got), "\t"); strings.Contains(out, hash) {
		t.Fatalf("result = %q, want the file to take stdout", out)
	}
	// The git dir is git's: a redirect there would rewrite config or hooks outside the sandbox.
	for _, target := range []string{".git/config", ".git/hooks/post-commit", "sub/../.git/HEAD"} {
		if out, bad := redirect(target); !bad || !strings.Contains(out, "lands in .git") {
			t.Fatalf("git > %s = %q (error %v), want the .git refusal", target, out, bad)
		}
	}
	if err := os.Mkdir(filepath.Join(f.repo.Dir, "taken"), 0o755); err != nil {
		t.Fatal(err)
	}
	if out, bad := redirect("taken"); !bad || !strings.Contains(out, "was not written") {
		t.Fatalf("git > directory = %q (error %v), want a visible write failure", out, bad)
	}
}
