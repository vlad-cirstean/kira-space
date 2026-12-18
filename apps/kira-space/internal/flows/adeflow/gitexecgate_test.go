package adeflow_test

import (
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/modelcontextprotocol/go-sdk/mcp"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/ade"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/repocfg"
	"github.com/kirathecat/kira-studio/internal/approvals"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// Auth git in exec; worktrees and branches in Bash.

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
	t.Run("a Bash worktree is adopted unasked and adds no approval item", func(t *testing.T) {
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

	t.Run("a Bash worktree of an existing branch", func(t *testing.T) {
		path := f.addWorktree(t, "feat/existing", "")
		if row := f.rows(t)["feat/existing"]; row.Worktree != path || row.Origin != "agent" {
			t.Fatalf("row = %+v, want agent row at %s", row, path)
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
		if hasRow(f.web) {
			t.Fatal("web is on the task before its first use")
		}
		// The repo is open, as when its Git module is: only open repos are watched.
		if _, err := f.app.W.AdeTask.Refresh(ctx, adewire.RefreshArgs{CodeRepoIDs: []string{f.web}}); err != nil {
			t.Fatal(err)
		}
		row := bashWorktree(t, f.app, f.webRepo.Dir, f.task.ID, "feat/web", "main")
		if row.CodeRepoID != f.web || !hasRow(f.web) {
			t.Fatalf("row = %+v, want a web row", row)
		}
	})

	t.Run("local and bookkeeping git is refused in exec and never asks", func(t *testing.T) {
		for c, want := range map[string]string{
			"reset --hard HEAD~1":            "runs locally",
			"commit --amend -m x":            "runs locally",
			"branch -D feat/one":             "runs locally",
			"worktree remove " + wt1:         "in Bash in your worktree",
			"switch main":                    "in Bash in your worktree",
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

	t.Run("a branch on another task runs with a note", func(t *testing.T) {
		other := createTask(t, f.app, "Other", f.api)
		f.repo.Branch("feat/theirs", "main")
		f.repo.Git("push", "-q", "origin", "feat/theirs")
		bashWorktree(t, f.app, f.repo.Dir, other.ID, "feat/theirs", "")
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

}

// A Bash worktree add starts the prepare script through the passive row.
func TestPassiveWorktreeSetup(t *testing.T) {
	f := newGateFixture(t)
	setPrepare(t, f.app, f.api, "echo prepared > prepared.txt")
	wt := f.addWorktree(t, "feat/prep", "main")
	testx.WaitUntil(t, waitFor, func() bool {
		row := f.rows(t)["feat/prep"]
		return row.Setup != nil && row.Setup.State == "ready"
	})
	if _, err := os.Stat(filepath.Join(wt, "prepared.txt")); err != nil {
		t.Fatalf("prepare script did not run: %v", err)
	}
}

func TestPassiveWorktreeDraftBaseWins(t *testing.T) {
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

func TestGitExecApprovalItem(t *testing.T) {
	f := newGateFixture(t)
	f.repo.Branch("feat/p", "main")
	f.repo.Git("push", "-q", "origin", "feat/p")
	f.addWorktree(t, "feat/p", "")
	f.askOnPush(t)
	ch := callTool(f.sess, "exec", map[string]any{"command": "git -C " + f.repo.Dir + " push origin --delete feat/p", "intent": "x"})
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

// A remote operand that is no configured remote reads as a URL in git, so a relative path would run
// another repo's receive hooks outside the sandbox.
func TestGitExecRemoteMustBeConfigured(t *testing.T) {
	f := newGateFixture(t)
	wt := f.addWorktree(t, "feat/r", "main")
	f.repo.Git("init", "-q", "--bare", filepath.Join(wt, "x"))
	g := "git -C " + wt + " "
	for _, c := range []string{"push x feat/r", "fetch x", "pull x main", "ls-remote x", "remote show x"} {
		out, bad := f.git(t, g+c)
		if !bad || !strings.Contains(out, "not a configured remote") || !strings.Contains(out, "Nothing ran") {
			t.Fatalf("%s = %q (error %v), want the unconfigured-remote refusal", c, out, bad)
		}
	}
	f.mustGit(t, g+"ls-remote origin")
}

// `> FILE` writes git's stdout as every exec path does; a failed write is an error.
func TestGitExecRedirect(t *testing.T) {
	f := newGateFixture(t)
	redirect := func(target string) (string, bool) {
		res := await(t, callTool(f.sess, "exec", map[string]any{"command": "git -C " + f.repo.Dir + " ls-remote origin > " + target, "intent": "flow test"}))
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

// Flags pass through to git except the few that run a program or name a URL; git takes no effect
// (an old client's is ignored) and no confirm. Contract ade-git-exec:
// tests/ui/ade-v2-git-exec.spec.ts reads #flagPush.
func TestGitExecPassThrough(t *testing.T) {
	f := newGateFixture(t)
	f.bare.Git("config", "receive.advertisePushOptions", "true")
	wt := f.addWorktree(t, "feat/p", "main")
	exec := func(command, effect string, extra map[string]any) *mcp.CallToolResult {
		args := map[string]any{"command": command, "intent": "flow test"}
		if effect != "" {
			args["effect"] = effect
		}
		for k, v := range extra {
			args[k] = v
		}
		return await(t, callTool(f.sess, "exec", args))
	}
	ran := func(res *mcp.CallToolResult) bool {
		return !res.IsError && strings.Contains(resultText(res), `"exitCode":0`)
	}
	g := "git -C " + wt + " "

	f.mustGit(t, g+"push -u --no-verify origin feat/p")
	if res := exec(g+"pull", "", nil); !ran(res) {
		t.Fatalf("pull without --ff-only = %s", resultText(res))
	}
	if res := exec(g+"fetch --prune --tags origin", "", nil); !ran(res) {
		t.Fatalf("fetch --prune --tags = %s", resultText(res))
	}
	if res := exec(g+"push origin feat/p", "read", nil); !ran(res) {
		t.Fatalf("push with an old client's effect read = %s", resultText(res))
	}

	for _, c := range []string{"fetch --upload-pack=true origin", "fetch --upload-p=true origin", "push --receive-pack=true origin feat/p"} {
		out, bad := f.git(t, g+c)
		if !bad || !strings.Contains(out, "runs a program or names a URL") || !strings.Contains(out, "Nothing ran") {
			t.Fatalf("%s = %q (error %v), want the flag refused", c, out, bad)
		}
	}
	for c, want := range map[string]string{"remote -v": "other remote commands are local", "status": "runs locally", "commit -m x": "runs locally"} {
		out, bad := f.git(t, g+c)
		if !bad || !strings.Contains(out, "in Bash") || !strings.Contains(out, want) {
			t.Fatalf("%s = %q (error %v), want the Bash text", c, out, bad)
		}
	}
	res := exec(g+"fetch origin", "", map[string]any{"confirm": "refresh"})
	// The git scope's schema has no confirm; a full-scope session answers "do not apply to git".
	if !res.IsError || !strings.Contains(resultText(res), "confirm") {
		t.Fatalf("git with confirm = %s, want the refusal", resultText(res))
	}
	f.noApprovalItems(t)

	f.askOnPush(t)
	out, bad := f.ask(t, g+"push --push-option=ci.skip origin feat/p", "ApprovalsService.List#flagPush", true)
	if bad {
		t.Fatalf("push --push-option under an ask rule = %s", out)
	}
}
