package adeflow_test

import (
	"context"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/dbmcp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/approvals"
	"github.com/kirathecat/kira-studio/internal/testx"
	"github.com/modelcontextprotocol/go-sdk/mcp"
)

// Network git through exec, local git in Bash, bookkeeping through state.

const gitScenario = "ade-git-exec"

var adoptMask = flowharness.Mask("id", "taskId", "branchId", "codeRepoId", "worktree", "addedAt", "tip", "base", "setup", "createdAt", "expiresAt", "session")

func gitIn(t *testing.T, dir string, args ...string) string {
	t.Helper()
	out, err := exec.Command("git", append([]string{"-C", dir}, args...)...).CombinedOutput()
	if err != nil {
		t.Fatalf("git %s in %s: %v\n%s", strings.Join(args, " "), dir, err, out)
	}
	return strings.TrimSpace(string(out))
}

type gitFixture struct {
	app  *flowharness.App
	repo *flowharness.Repo
	api  string
	task adewire.Task
	sess *mcp.ClientSession
}

func newGitFixture(t *testing.T) *gitFixture {
	t.Helper()
	app := flowharness.New(t)
	repo, _ := cloneWithMain(app, filepath.Join(app.Work, "api"))
	api := importRepo(t, app, repo.Dir)
	saveWorkflow(t, app, "flow", flowYAML("flow", onceStepYML))
	task := createTask(t, app, "Fix login", "flow", api.ID)
	return &gitFixture{app: app, repo: repo, api: api.ID, task: task, sess: grantGit(t, app, "git-session", task.ID, repo.Dir)}
}

// grantGit opens a git-scope session client, as a session without db_mcp gets.
func grantGit(t *testing.T, app *flowharness.App, id, taskID, cwd string) *mcp.ClientSession {
	t.Helper()
	entry, release, err := app.W.DbMcpSessions.Grant(dbmcp.SessionIdentity{SessionID: id, TaskID: taskID, Cwd: cwd, Scope: dbmcp.ScopeGit})
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(release)
	sess := sessionClient(t, sessionEntry{URL: entry.URL, Headers: entry.Headers})
	t.Cleanup(func() { _ = sess.Close() })
	return sess
}

// git runs one command through exec and returns its result text and refusal or failure.
func (f *gitFixture) git(t *testing.T, command string) (string, bool) {
	t.Helper()
	effect := "write"
	if c, err := execcmd.ParseGit(strings.Fields(command)); err == nil {
		effect = string(c.Effect)
	}
	res := await(t, callTool(f.sess, "exec", map[string]any{"command": command, "intent": "flow test", "effect": effect}))
	return resultText(res), res.IsError
}

func (f *gitFixture) mustGit(t *testing.T, command string) string {
	t.Helper()
	out, bad := f.git(t, command)
	if bad || strings.Contains(out, `"exitCode":`) && !strings.Contains(out, `"exitCode":0`) {
		t.Fatalf("%s = %s", command, out)
	}
	return out
}

// ask answers a rule-gated command's exec.run item, optionally recording it as contract key.
func (f *gitFixture) ask(t *testing.T, command, key string, approve bool) (string, bool) {
	t.Helper()
	effect := "write"
	if c, err := execcmd.ParseGit(strings.Fields(command)); err == nil {
		effect = string(c.Effect)
	}
	ch := callTool(f.sess, "exec", map[string]any{"command": command, "intent": "flow test", "effect": effect})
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
	if key != "" {
		f.app.Contract(t, gitScenario, key, it, flowharness.Mask("id", "requestId", "expiresAtMs", "createdAt", "expiresAt", "startedAt", "durationMs"))
	}
	answerItem(t, f.app, it, approve)
	res := await(t, ch)
	return resultText(res), res.IsError
}

func (f *gitFixture) call() agentmcp.SpaceCall { return agentmcp.SpaceCall{TaskID: f.task.ID} }

// addWorktree runs state worktree.add and returns the folder Kira picked.
func (f *gitFixture) addWorktree(t *testing.T, branch, base string) string {
	t.Helper()
	res, err := f.app.W.AdeBoard.AddWorktree(context.Background(), f.call(), agentmcp.AddWorktreeArgs{Repo: "api", Branch: branch, Base: base})
	if err != nil {
		t.Fatalf("worktree.add %s: %v", branch, err)
	}
	return res.Worktree
}

func (f *gitFixture) row(t *testing.T) adewire.Branch {
	t.Helper()
	return branchOf(t, board(t, f.app), f.task.ID, f.api)
}

// Local git is plain Bash; state names the worktrees and branches. Contract ade-git-exec:
// tests/ui/ade-v2-git-exec.spec.ts reads these.
func TestStateGitBookkeeping(t *testing.T) {
	f := newGitFixture(t)
	ctx := context.Background()
	var wt string

	t.Run("worktree.add names the draft row and adopts the folder", func(t *testing.T) {
		wt = f.addWorktree(t, "feat/login", "main")
		row := f.row(t)
		if row.Name != "feat/login" || row.Worktree != wt || row.Base != "main" {
			t.Fatalf("row = %q at %q on %q, want feat/login at %q on main", row.Name, row.Worktree, row.Base, wt)
		}
		f.app.Contract(t, gitScenario, "AdeTaskService.Board#adopted", []adewire.Branch{row}, adoptMask)
	})

	t.Run("branch.switch moves the row and keeps the folder", func(t *testing.T) {
		before := f.row(t)
		if _, err := f.app.W.AdeBoard.SwitchBranch(ctx, f.call(), agentmcp.SwitchBranchArgs{Worktree: wt, Branch: "feat/login-2", Base: "feat/login"}); err != nil {
			t.Fatal(err)
		}
		row := f.row(t)
		if row.ID != before.ID || row.Name != "feat/login-2" || row.Worktree != wt {
			t.Fatalf("row = %q at %q (id %s), want feat/login-2 at %q (id %s)", row.Name, row.Worktree, row.ID, wt, before.ID)
		}
		f.app.Contract(t, gitScenario, "AdeTaskService.Board#followed", []adewire.Branch{row}, adoptMask)
	})

	t.Run("branch.rename renames the row", func(t *testing.T) {
		before := f.row(t)
		if _, err := f.app.W.AdeBoard.RenameBranch(ctx, f.call(), agentmcp.RenameBranchArgs{Branch: "feat/login-2", Name: "feat/login-3"}); err != nil {
			t.Fatal(err)
		}
		row := f.row(t)
		if row.ID != before.ID || row.Name != "feat/login-3" {
			t.Fatalf("row = %q (id %s), want feat/login-3 (id %s)", row.Name, row.ID, before.ID)
		}
	})

	t.Run("commit, diff and log run in Bash and the row follows", func(t *testing.T) {
		if err := os.WriteFile(filepath.Join(wt, "a.txt"), []byte("a\n"), 0o644); err != nil {
			t.Fatal(err)
		}
		gitIn(t, wt, "add", "a.txt")
		gitIn(t, wt, "commit", "-m", "add-a")
		testx.WaitUntil(t, waitFor, func() bool { return f.row(t).Ahead == 1 })
	})

	t.Run("refusals", func(t *testing.T) {
		for _, c := range []struct {
			name string
			err  error
			want string
		}{
			{"switch to main", errOf(f.app.W.AdeBoard.SwitchBranch(ctx, f.call(), agentmcp.SwitchBranchArgs{Worktree: wt, Branch: "main"})), "main"},
			{"switch in a folder off the task", errOf(f.app.W.AdeBoard.SwitchBranch(ctx, f.call(), agentmcp.SwitchBranchArgs{Worktree: f.app.Work, Branch: "x", Base: "main"})), "not a registered repo"},
			{"rename of a branch that is not yours", errOf(f.app.W.AdeBoard.RenameBranch(ctx, f.call(), agentmcp.RenameBranchArgs{Branch: "main", Name: "x"})), "No created branch"},
			{"unknown base", errOf(f.app.W.AdeBoard.AddWorktree(ctx, f.call(), agentmcp.AddWorktreeArgs{Repo: "api", Branch: "feat/c", Base: "nope"})), "nope"},
		} {
			if c.err == nil || !strings.Contains(c.err.Error(), c.want) {
				t.Fatalf("%s = %v, want a refusal with %q", c.name, c.err, c.want)
			}
		}
		n := 0
		for _, br := range board(t, f.app).Branches {
			if br.TaskID == f.task.ID {
				n++
			}
		}
		if n != 1 {
			t.Fatalf("task has %d rows after refusals, want 1", n)
		}
	})

	t.Run("worktree.add with a start branch stacks the row", func(t *testing.T) {
		other := f.addWorktree(t, "feat/b", "feat/login-3")
		var a, b adewire.Branch
		for _, br := range board(t, f.app).Branches {
			switch br.Name {
			case "feat/login-3":
				a = br
			case "feat/b":
				b = br
			}
		}
		if b.Base != "feat/login-3" || b.BaseBranchID != a.ID || b.Worktree != other {
			t.Fatalf("feat/b = base %q (%s) at %q, want base feat/login-3 (%s) at %q", b.Base, b.BaseBranchID, b.Worktree, a.ID, other)
		}
	})
}

func errOf[T any](_ T, err error) error { return err }

// Bash git outside state is followed by the watcher; outside removal of a branch or folder flags
// the row.
func TestGitBashChange(t *testing.T) {
	f := newGitFixture(t)
	wt := f.addWorktree(t, "feat/ext", "main")

	t.Run("switch in Bash re-points the row", func(t *testing.T) {
		before := f.row(t)
		gitIn(t, wt, "switch", "-c", "feat/ext-2")
		testx.WaitUntil(t, waitFor, func() bool { return f.row(t).Name == "feat/ext-2" })
		if row := f.row(t); row.ID != before.ID || row.Worktree != wt {
			t.Fatalf("row = %q at %q (id %s), want feat/ext-2 at %q (id %s)", row.Name, row.Worktree, row.ID, wt, before.ID)
		}
	})

	t.Run("a detached folder keeps the row and shows the mismatch", func(t *testing.T) {
		gitIn(t, wt, "switch", "--detach")
		testx.WaitUntil(t, waitFor, func() bool { return f.row(t).Detached != nil })
		row := f.row(t)
		if row.Name != "feat/ext-2" || row.Detached.Head != "" {
			t.Fatalf("row = %q detached %+v, want feat/ext-2 on a detached commit", row.Name, row.Detached)
		}
		f.app.Contract(t, gitScenario, "AdeTaskService.Board#detached", []adewire.Branch{row}, adoptMask)
	})

	t.Run("branch deleted in Bash flags the row", func(t *testing.T) {
		gitIn(t, f.repo.Dir, "worktree", "remove", "--force", wt)
		gitIn(t, f.repo.Dir, "branch", "-D", "feat/ext-2")
		testx.WaitUntil(t, waitFor, func() bool { return f.row(t).BranchMissing })
		f.app.Contract(t, gitScenario, "AdeTaskService.Board#missing", []adewire.Branch{f.row(t)}, adoptMask)
	})
}

// rawLines is the raw view's lines: tokens joined, a break before each wrapped token.
func rawLines(v *execcmd.View) []string {
	var out []string
	var cur strings.Builder
	for i, tk := range v.Tokens {
		if tk.Wrap {
			out = append(out, cur.String())
			cur.Reset()
		} else if i > 0 && !tk.Join {
			cur.WriteByte(' ')
		}
		cur.WriteString(tk.Text)
	}
	return append(out, cur.String())
}

func fieldOrder(v *execcmd.View) string {
	ids := make([]string, len(v.Fields))
	for i, f := range v.Fields {
		ids[i] = f.ID
	}
	return strings.Join(ids, " ")
}
