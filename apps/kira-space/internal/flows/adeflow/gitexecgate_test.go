package adeflow_test

import (
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/repocfg"
	"github.com/kirathecat/kira-studio/internal/approvals"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// Branch actions through git in exec.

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
	saveWorkflow(t, app, "flow", flowYAML("flow", onceStepYML))
	task := createTask(t, app, "Fix login", "flow", api.ID)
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

	wt1, wt2 := f.newWorktree(t), f.wtOf("api")
	t.Run("worktree add runs unasked and adds no approval item", func(t *testing.T) {
		f.mustGit(t, "git -C "+f.repo.Dir+" worktree add "+wt1+" -b feat/one")
		f.noApprovalItems(t)
		testx.WaitUntil(t, waitFor, func() bool {
			for _, r := range opsNow(t, f.app) {
				if r.Category == "exec" && r.Kind == "git" && strings.Contains(deref(r.Command), "worktree add") {
					return true
				}
			}
			return false
		})
	})

	t.Run("second worktree add on the same branch is refused by git and leaves the row", func(t *testing.T) {
		before := f.rows(t)
		out, bad := f.git(t, "git -C "+f.repo.Dir+" worktree add "+wt2+" feat/one")
		if !bad && !strings.Contains(out, `"exitCode":128`) {
			t.Fatalf("output = %s, want git to refuse a branch checked out elsewhere", out)
		}
		if after := f.rows(t); len(after) != len(before) || after["feat/one"].ID != before["feat/one"].ID {
			t.Fatalf("rows = %v, want %v", after, before)
		}
	})

	t.Run("worktree add of an existing branch", func(t *testing.T) {
		f.mustGit(t, "git -C "+f.repo.Dir+" worktree add "+wt2+" feat/existing")
		if row := f.rows(t)["feat/existing"]; row.Worktree != wt2 || row.Origin != "agent" {
			t.Fatalf("row = %+v, want agent row at %s", row, wt2)
		}
	})

	t.Run("a repo off the task is refused until it is declared", func(t *testing.T) {
		out, bad := f.git(t, "git -C "+f.webRepo.Dir+" worktree add "+f.wtOf("web")+" -b feat/web")
		if !bad || !strings.Contains(out, "not on this task") || !strings.Contains(out, "repo.declare") || !strings.Contains(out, `"repos": ["web"]`) {
			t.Fatalf("output = %q (error %v), want the declare hint", out, bad)
		}
		if _, err := f.app.W.AdeBoard.DeclareRepos(ctx, f.task.ID, []string{"web"}); err != nil {
			t.Fatalf("declare: %v", err)
		}
		path := f.wtOf("web")
		f.mustGit(t, "git -C "+f.webRepo.Dir+" worktree add "+path+" -b feat/web")
		if row := f.rows(t)["feat/web"]; row.CodeRepoID != f.web || row.Worktree != path {
			t.Fatalf("row = %+v, want web row at %s", row, path)
		}
	})

	t.Run("history rewrites are refused and never ask", func(t *testing.T) {
		for _, c := range []string{"reset --hard HEAD~1", "rebase main", "push --force origin feat/one", "commit --amend -m x", "branch -f feat/one main", "config --get remote.origin.url"} {
			out, bad := f.git(t, "git -C "+wt1+" "+c)
			if !bad || !strings.Contains(out, "Nothing ran") {
				t.Fatalf("%s = %q (error %v), want a refusal", c, out, bad)
			}
		}
		f.noApprovalItems(t)
	})

	t.Run("a destructive command asks and a denial runs nothing", func(t *testing.T) {
		out, bad := f.ask(t, "git -C "+f.repo.Dir+" branch -D feat/one", "", false)
		if !bad {
			t.Fatalf("denied branch -D = %s, want an error", out)
		}
		if got := f.repo.Git("branch", "--list", "feat/one"); !strings.Contains(got, "feat/one") {
			t.Fatalf("branch feat/one is gone after a denial")
		}
	})

	t.Run("main is reserved", func(t *testing.T) {
		out, bad := f.git(t, "git -C "+wt1+" branch -m main")
		if !bad || !strings.Contains(out, "belongs to the repo") && !strings.Contains(out, "reserved") && !strings.Contains(out, "main") {
			t.Fatalf("branch -m main = %q (error %v), want a refusal", out, bad)
		}
		if f.rows(t)["feat/one"].ID == "" {
			t.Fatal("row feat/one lost")
		}
	})

	t.Run("branch -m keeps the upstream the way git does and push carries it to the remote", func(t *testing.T) {
		if out, bad := f.ask(t, "git -C "+wt1+" push -u origin feat/one:feat/one", "", true); bad {
			t.Fatalf("push = %s", out)
		}
		f.mustGit(t, "git -C "+wt1+" branch -m feat/one-renamed")
		if row := f.rows(t)["feat/one-renamed"]; row.ID == "" {
			t.Fatalf("rows = %v, want feat/one-renamed", f.rows(t))
		}
		if up := gitIn(t, wt1, "rev-parse", "--abbrev-ref", "feat/one-renamed@{upstream}"); up != "origin/feat/one" {
			t.Fatalf("upstream = %q, want origin/feat/one kept", up)
		}
		if out, bad := f.ask(t, "git -C "+wt1+" push origin feat/one-renamed:feat/one-renamed", "", true); bad {
			t.Fatalf("push renamed = %s", out)
		}
		if out, _ := f.ask(t, "git -C "+wt1+" push origin --delete feat/one", "", true); strings.Contains(out, "refused") {
			t.Fatalf("push --delete = %s", out)
		}
		if got := f.bare.Git("branch", "--list"); strings.Contains(got, "feat/one\n") || !strings.Contains(got, "feat/one-renamed") {
			t.Fatalf("remote branches = %q, want only feat/one-renamed", got)
		}
	})

	t.Run("a branch on another task is not yours", func(t *testing.T) {
		other := createTask(t, f.app, "Other", "flow", f.api)
		f.repo.Branch("feat/theirs", "main")
		otherWT := f.wtOf("api")
		sess := grantGit(t, f.app, "other-session", other.ID, f.repo.Dir)
		out := await(t, callTool(sess, "exec", map[string]any{"command": "git -C " + f.repo.Dir + " worktree add " + otherWT + " feat/theirs", "intent": "x", "effect": "write"}))
		if out.IsError {
			t.Fatalf("other task worktree add = %s", resultText(out))
		}
		// Kira's gate refuses before git runs; these texts are the gate's, never git's.
		for _, c := range []struct{ cmd, want string }{
			{"worktree add " + f.wtOf("api") + " feat/theirs", `is already on task "Other"`},
			{"branch -m feat/theirs feat/mine", `not yours to rename`},
			{"branch -D feat/theirs", `not yours to delete`},
			{"push origin --delete feat/theirs", `not yours to delete`},
		} {
			text, bad := f.git(t, "git -C "+f.repo.Dir+" "+c.cmd)
			if !bad || !strings.Contains(text, c.want) || !strings.Contains(text, "Nothing ran") {
				t.Fatalf("%s = %q (error %v), want the gate refusal %q", c.cmd, text, bad, c.want)
			}
		}
	})

	t.Run("a branch of another task that no worktree holds is still not yours", func(t *testing.T) {
		other := createTask(t, f.app, "Idle owner", "flow", f.api)
		sess := grantGit(t, f.app, "idle-session", other.ID, f.repo.Dir)
		idleWT := f.wtOf("api")
		if out := await(t, callTool(sess, "exec", map[string]any{"command": "git -C " + f.repo.Dir + " worktree add " + idleWT + " -b feat/idle", "intent": "x", "effect": "write"})); out.IsError {
			t.Fatalf("idle worktree add = %s", resultText(out))
		}
		gitIn(t, idleWT, "switch", "--detach")
		text, bad := f.git(t, "git -C "+f.repo.Dir+" branch -D feat/idle")
		if !bad || !strings.Contains(text, `not yours to delete`) {
			t.Fatalf("branch -D feat/idle = %q (error %v), want the gate refusal", text, bad)
		}
	})

	t.Run("a branch no task owns is not deleted, on the remote or locally when it tracks one", func(t *testing.T) {
		f.repo.Branch("feat/colleague", "main")
		f.repo.Git("push", "-q", "-u", "origin", "feat/colleague")
		for _, c := range []struct{ cmd, want string }{
			{"push origin --delete feat/colleague", "not a branch of this task"},
			{"branch -D feat/colleague", "tracks origin/feat/colleague"},
		} {
			text, bad := f.git(t, "git -C "+f.repo.Dir+" "+c.cmd)
			if !bad || !strings.Contains(text, c.want) || !strings.Contains(text, "Nothing ran") {
				t.Fatalf("%s = %q (error %v), want the gate refusal %q", c.cmd, text, bad, c.want)
			}
		}
		if got := f.bare.Git("branch", "--list", "feat/colleague"); !strings.Contains(got, "feat/colleague") {
			t.Fatalf("remote branches = %q, want feat/colleague kept", got)
		}
	})

	t.Run("reserved branches are never deleted from the remote", func(t *testing.T) {
		setRepoFile(t, f.app, f.api, func(rf *repocfg.File) { rf.IntegrationBranches = []string{"develop"} })
		for _, c := range []string{"push origin --delete main", "push origin --delete develop", "push origin --delete refs/heads/main", "push origin --delete heads/develop"} {
			text, bad := f.git(t, "git -C "+wt1+" "+c)
			if !bad || !strings.Contains(text, "belongs to the repo") || !strings.Contains(text, "Nothing ran") {
				t.Fatalf("%s = %q (error %v), want the reserved-branch refusal", c, text, bad)
			}
		}
	})

	t.Run("concurrent worktree adds serialize", func(t *testing.T) {
		var wg sync.WaitGroup
		paths := make([]string, 6)
		for i := range paths {
			paths[i] = f.wtOf("api")
			wg.Add(1)
			go func() {
				defer wg.Done()
				f.mustGit(t, fmt.Sprintf("git -C %s worktree add %s -b feat/par-%d", f.repo.Dir, paths[i], i))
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

func TestGitExecTwenty(t *testing.T) {
	f := newGateFixture(t)
	for i := range 20 {
		f.mustGit(t, fmt.Sprintf("git -C %s worktree add %s -b feat/n-%d", f.repo.Dir, f.wtOf("api"), i))
	}
	if n := len(f.rows(t)); n != 20 {
		t.Fatalf("rows = %d, want 20", n)
	}
}

func TestGitExecWaitsForSetup(t *testing.T) {
	f := newGateFixture(t)
	setPrepare(t, f.app, f.api, "echo prepared > prepared.txt")
	path := f.wtOf("api")
	out := f.mustGit(t, "git -C "+f.repo.Dir+" worktree add "+path+" -b feat/prep")
	if !strings.Contains(out, "ready") {
		t.Fatalf("result = %s, want worktree ready", out)
	}
	if _, err := os.Stat(filepath.Join(path, "prepared.txt")); err != nil {
		t.Fatalf("prepare script did not run: %v", err)
	}
	if row := f.rows(t)["feat/prep"]; row.Setup == nil || row.Setup.State != "ready" {
		t.Fatalf("setup = %+v, want ready", row.Setup)
	}
}

func TestGitExecDraftBaseWins(t *testing.T) {
	f := newGateFixture(t)
	f.repo.Branch("feat/draft-base", "main")
	f.repo.Branch("feat/start", "main")
	draft := branchOf(t, board(t, f.app), f.task.ID, f.api)
	if err := f.app.W.AdeTask.SetBranchBase(ctx, adewire.SetBranchBaseArgs{BranchID: draft.ID, Base: adewire.BaseChoice{Ref: "feat/draft-base"}}); err != nil {
		t.Fatalf("SetBranchBase: %v", err)
	}
	f.mustGit(t, "git -C "+f.repo.Dir+" worktree add "+f.wtOf("api")+" -b feat/named feat/start")
	row := f.rows(t)["feat/named"]
	if row.ID != draft.ID || row.Base != "feat/draft-base" {
		t.Fatalf("row = %s on %q, want draft %s on feat/draft-base", row.ID, row.Base, draft.ID)
	}
}

// A run working on the branch keeps its name and checkout.
func TestGitExecRunHoldsRow(t *testing.T) {
	app := flowharness.New(t)
	hold := filepath.Join(app.Work, "release")
	claude(app, map[string][]fakeagent.Action{"*": {{WaitBefore: hold, Name: "done"}}})
	repo, _ := cloneWithMain(app, filepath.Join(app.Work, "api"))
	api := importRepo(t, app, repo.Dir)
	saveWorkflow(t, app, "flow", flowYAML("flow", onceStepYML+"    sandbox:\n      access: write\n"))
	task := createTask(t, app, "Fix login", "flow", api.ID)
	f := &gitFixture{app: app, repo: repo, api: api.ID, task: task, sess: grantGit(t, app, "git-session", task.ID, repo.Dir)}
	path := f.newWorktree(t)
	f.mustGit(t, "git -C "+repo.Dir+" worktree add "+path+" -b feat/held")
	if _, err := app.W.AdeTask.StartRun(ctx, adewire.StartRunArgs{TaskID: task.ID}); err != nil {
		t.Fatalf("StartRun: %v", err)
	}
	testx.WaitUntil(t, waitFor, func() bool { r, ok := latestRun(t, app, task.ID, "one"); return ok && r.State == "running" })
	t.Cleanup(func() { _ = os.WriteFile(hold, nil, 0o644) })

	for _, c := range []string{"branch -m feat/renamed", "switch -c feat/other", "fetch origin", "push origin feat/held"} {
		out, bad := f.git(t, "git -C "+path+" "+c)
		if !bad {
			t.Fatalf("%s = %q, want a refusal while the run holds the row", c, out)
		}
	}
	if row := f.rows(t)["feat/held"]; row.ID == "" || row.Worktree != path {
		t.Fatalf("rows = %v, want feat/held kept at %s", f.rows(t), path)
	}
}

// A switch in the row folder is refused for a branch with an open change request, reserved or
// taken.
func TestGitExecSwitchRefusals(t *testing.T) {
	f := newGateFixture(t)
	f.repo.Branch("feat/free", "main")
	f.repo.Branch("feat/taken", "main")
	path := f.newWorktree(t)
	f.mustGit(t, "git -C "+f.repo.Dir+" worktree add "+path+" -b feat/own")
	other := createTask(t, f.app, "Other", "flow", f.api)
	sess := grantGit(t, f.app, "other-session", other.ID, f.repo.Dir)
	res := await(t, callTool(sess, "exec", map[string]any{"command": "git -C " + f.repo.Dir + " worktree add " + f.wtOf("api") + " feat/taken", "intent": "x", "effect": "write"}))
	if res.IsError {
		t.Fatalf("other task adds feat/taken = %s", resultText(res))
	}
	for _, c := range []struct{ cmd, want string }{
		{"switch main", "belongs to the repo"},
		{"switch feat/taken", "already on task"},
	} {
		out, bad := f.git(t, "git -C "+path+" "+c.cmd)
		if !bad || !strings.Contains(out, c.want) {
			t.Fatalf("%s = %q (error %v), want %q", c.cmd, out, bad, c.want)
		}
	}
	f.mustGit(t, "git -C "+path+" switch feat/free")
	if row := f.rows(t)["feat/free"]; row.Worktree != path {
		t.Fatalf("rows = %v, want feat/free at %s", f.rows(t), path)
	}
}

func TestGitExecMultiWorktree(t *testing.T) {
	f := newGateFixture(t)
	a, b := f.wtOf("api"), f.wtOf("api")
	f.mustGit(t, "git -C "+f.repo.Dir+" worktree add "+a+" -b feat/a")
	f.mustGit(t, "git -C "+f.repo.Dir+" worktree add "+b+" -b feat/b")
	if rows := f.rows(t); len(rows) != 2 || rows["feat/a"].Worktree != a || rows["feat/b"].Worktree != b {
		t.Fatalf("rows = %v, want feat/a and feat/b in their folders", rows)
	}
	if out, bad := f.ask(t, "git -C "+f.repo.Dir+" worktree remove "+a, "", true); bad {
		t.Fatalf("worktree remove = %s", out)
	}
	if _, err := os.Stat(a); !os.IsNotExist(err) {
		t.Fatalf("worktree %s still exists", a)
	}
	testx.WaitUntil(t, waitFor, func() bool { _, ok := f.rows(t)["feat/a"]; return ok })
	if rows := f.rows(t); rows["feat/b"].Worktree != b {
		t.Fatalf("rows = %v, want feat/b untouched", rows)
	}
}

func TestGitExecApprovalItem(t *testing.T) {
	f := newGateFixture(t)
	path := f.newWorktree(t)
	f.mustGit(t, "git -C "+f.repo.Dir+" worktree add "+path+" -b feat/p")
	ch := callTool(f.sess, "exec", map[string]any{"command": "git -C " + f.repo.Dir + " worktree remove " + path, "intent": "x", "effect": "destructive"})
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

// A non-empty confirm raises the card on an allowed git write, as on every exec path.
func TestGitExecConfirmAsks(t *testing.T) {
	f := newGateFixture(t)
	ch := callTool(f.sess, "exec", map[string]any{"command": "git -C " + f.repo.Dir + " branch feat/careful", "intent": "flow test", "effect": "write", "confirm": "adds a branch the team sees"})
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
	if got := f.repo.Git("branch", "--list", "feat/careful"); strings.Contains(got, "feat/careful") {
		t.Fatalf("branch exists after a denied card: %q", got)
	}
	f.mustGit(t, "git -C "+f.repo.Dir+" branch feat/careful")
}

// `> FILE` writes git's stdout as every exec path does; a failed write is an error.
func TestGitExecRedirect(t *testing.T) {
	f := newGateFixture(t)
	redirect := func(target string) (string, bool) {
		res := await(t, callTool(f.sess, "exec", map[string]any{"command": "git -C " + f.repo.Dir + " log --oneline > " + target, "intent": "flow test", "effect": "write"}))
		return resultText(res), res.IsError
	}
	out, bad := redirect("log.txt")
	got, err := os.ReadFile(filepath.Join(f.repo.Dir, "log.txt"))
	if bad || err != nil || len(got) == 0 {
		t.Fatalf("git > file = %q (error %v), file %q (%v), want the log in the file", out, bad, got, err)
	}
	if hash, _, _ := strings.Cut(string(got), " "); strings.Contains(out, hash) {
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

// A read verb runs no reconcile; a branch switched behind Kira's back is followed after the next
// write.
func TestGitExecReadSkipsReconcile(t *testing.T) {
	f := newGateFixture(t)
	wt := f.newWorktree(t)
	f.mustGit(t, "git -C "+f.repo.Dir+" worktree add "+wt+" -b feat/r0")
	gitIn(t, wt, "switch", "-c", "feat/behind")
	f.mustGit(t, "git -C "+wt+" status")
	if rows := f.rows(t); rows["feat/r0"].ID == "" || rows["feat/behind"].ID != "" {
		t.Fatalf("rows after a read = %v, want the row still on feat/r0", rows)
	}
	f.mustGit(t, "git -C "+wt+" branch feat/side")
	if rows := f.rows(t); rows["feat/behind"].ID == "" {
		t.Fatalf("rows after a write = %v, want the row on feat/behind", rows)
	}
}

func deref(s *string) string {
	if s == nil {
		return ""
	}
	return *s
}
