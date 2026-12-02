package adeflow_test

import (
	"encoding/json"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/ade"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/dbmcp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/approvals"
	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/internal/testx"
	"github.com/modelcontextprotocol/go-sdk/mcp"
)

// Git through exec: a task session runs plain git, the task rows follow it. Contract ade-git-exec:
// tests/ui/ade-v2-git-exec.spec.ts reads these.

const gitScenario = "ade-git-exec"

var adoptMask = flowharness.Mask("id", "taskId", "branchId", "codeRepoId", "worktree", "addedAt", "tip", "base", "setup", "createdAt", "expiresAt", "session")

// gitIn runs git in dir and returns its trimmed output.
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

// grantGit opens a git-scope session client for the task, as a session without db_mcp gets.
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

// git runs one command through exec and returns the result text and whether it was refused or failed.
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

// ask runs a command the rules ask about: it waits for the exec.run item, optionally records it as
// contract key, answers it and returns the result text.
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
	if key == "ApprovalsService.List#worktreeRemove" {
		checkRemoveView(t, it.Payload, command)
	}
	if key != "" {
		f.app.Contract(t, gitScenario, key, it, flowharness.Mask("id", "requestId", "expiresAtMs", "createdAt", "expiresAt", "startedAt", "durationMs"))
	}
	answerItem(t, f.app, it, approve)
	res := await(t, ch)
	return resultText(res), res.IsError
}

// checkRemoveView asserts the card names the action and the worktree path first, then the force flag, and
// shows the directory only in the header (no directory field).
func checkRemoveView(t *testing.T, payload []byte, command string) {
	t.Helper()
	var p struct {
		Stage *struct {
			Raw  string        `json:"raw"`
			View *execcmd.View `json:"view"`
		} `json:"stage"`
	}
	if err := json.Unmarshal(payload, &p); err != nil || p.Stage == nil || p.Stage.View == nil {
		t.Fatalf("payload has no view: %v %s", err, payload)
	}
	words := strings.Fields(command)
	head := strings.Join(words[:5], " ")
	if lines := rawLines(p.Stage.View); len(lines) != 3 || lines[0] != head || lines[1] != "--force" || lines[2] != words[len(words)-1] {
		t.Fatalf("raw lines = %q, want %q, --force and the path", lines, head)
	}
	if got := fieldOrder(p.Stage.View); got != "action path force" {
		t.Fatalf("card order = %q, want action path force", got)
	}
	got := map[string]string{}
	for _, f := range p.Stage.View.Fields {
		if f.ID == "directory" {
			t.Fatalf("directory field %v: the header shows the folder", f)
		}
		if f.ID == "path" && f.Group != "subject" {
			t.Fatalf("path group = %q, want subject", f.Group)
		}
		var vals []string
		for _, v := range f.Values {
			var sb strings.Builder
			for _, part := range v.Parts {
				if sb.Len() > 0 && !part.Join {
					sb.WriteByte(' ')
				}
				sb.WriteString(part.Text)
			}
			vals = append(vals, sb.String())
		}
		got[f.ID] = strings.Join(vals, "|")
	}
	if got["action"] != "worktree remove" || got["path"] != words[len(words)-1] {
		t.Fatalf("fields = %v, want action worktree remove and path %s", got, words[len(words)-1])
	}
}

func (f *gitFixture) newWorktree(t *testing.T) string {
	t.Helper()
	return f.wtOf("api")
}

// wtOf is a fresh worktree folder for the repo, as state.yaml offers it.
func (f *gitFixture) wtOf(repo string) string {
	return filepath.Join(ade.WorktreesBase(f.app.Home), repo, ids.New(ids.Worktree))
}

func (f *gitFixture) row(t *testing.T) adewire.Branch {
	t.Helper()
	return branchOf(t, board(t, f.app), f.task.ID, f.api)
}

func TestGitExec(t *testing.T) {
	f := newGitFixture(t)
	wt := f.newWorktree(t)

	t.Run("worktree add names the draft row and adopts the folder", func(t *testing.T) {
		out := f.mustGit(t, "git -C "+f.repo.Dir+" worktree add "+wt+" -b feat/login")
		if !strings.Contains(out, "Kira") && !strings.Contains(out, "kira") {
			t.Fatalf("result = %s, want a note about the task row", out)
		}
		row := f.row(t)
		if row.Name != "feat/login" || row.Worktree != wt {
			t.Fatalf("row = %q at %q, want feat/login at %q", row.Name, row.Worktree, wt)
		}
		f.app.Contract(t, gitScenario, "AdeTaskService.Board#adopted", []adewire.Branch{row}, adoptMask)
	})

	t.Run("switch -c moves the row and keeps the folder", func(t *testing.T) {
		before := f.row(t)
		f.mustGit(t, "git -C "+wt+" switch -c feat/login-2")
		row := f.row(t)
		if row.ID != before.ID || row.Name != "feat/login-2" || row.Worktree != wt {
			t.Fatalf("row = %q at %q (id %s), want feat/login-2 at %q (id %s)", row.Name, row.Worktree, row.ID, wt, before.ID)
		}
		f.app.Contract(t, gitScenario, "AdeTaskService.Board#followed", []adewire.Branch{row}, adoptMask)
	})

	t.Run("branch -m renames the row", func(t *testing.T) {
		before := f.row(t)
		f.mustGit(t, "git -C "+wt+" branch -m feat/login-3")
		row := f.row(t)
		if row.ID != before.ID || row.Name != "feat/login-3" {
			t.Fatalf("row = %q (id %s), want feat/login-3 (id %s)", row.Name, row.ID, before.ID)
		}
	})

	t.Run("commit and diff run in the row folder", func(t *testing.T) {
		if err := os.WriteFile(filepath.Join(wt, "a.txt"), []byte("a\n"), 0o644); err != nil {
			t.Fatal(err)
		}
		f.mustGit(t, "git -C "+wt+" add a.txt")
		f.mustGit(t, "git -C "+wt+" commit -m add-a")
		if out := f.mustGit(t, "git -C "+wt+" log --oneline"); !strings.Contains(out, "add-a") {
			t.Fatalf("log = %s", out)
		}
	})

	t.Run("refusals", func(t *testing.T) {
		for _, c := range []struct{ cmd, want string }{
			{"git -C " + wt + " switch main", "belongs to the repo"},
			{"git -C " + f.repo.Dir + " switch -c other", "stays on its branch"},
			{"git -C " + f.repo.Dir + " worktree add " + filepath.Join(f.app.Work, "elsewhere") + " -b x", "wt_"},
			{"git -C " + wt + " reset --hard HEAD~1", "history"},
			{"git -C " + f.app.Work + " status", "not a registered repo"},
		} {
			out, bad := f.git(t, c.cmd)
			if !bad || !strings.Contains(out, c.want) {
				t.Fatalf("%s = %q (error %v), want a refusal with %q", c.cmd, out, bad, c.want)
			}
		}
	})

	t.Run("worktree remove and branch delete detach the row", func(t *testing.T) {
		if out, bad := f.ask(t, "git -C "+f.repo.Dir+" worktree remove --force "+wt, "ApprovalsService.List#worktreeRemove", true); bad {
			t.Fatalf("worktree remove = %s", out)
		}
		if out, bad := f.ask(t, "git -C "+f.repo.Dir+" branch -D feat/login-3", "", true); bad {
			t.Fatalf("branch -D = %s", out)
		}
		testx.WaitUntil(t, waitFor, func() bool { return f.row(t).Name == "" })
	})
}

// A plain git command outside exec (a terminal, Bash) is followed by the watcher pass; a branch and
// folder removed outside Kira Space flag the row.
func TestGitExecExternalChange(t *testing.T) {
	f := newGitFixture(t)
	wt := f.newWorktree(t)
	f.mustGit(t, "git -C "+f.repo.Dir+" worktree add "+wt+" -b feat/ext")

	t.Run("switch in a terminal re-points the row", func(t *testing.T) {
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

	t.Run("branch deleted outside Kira flags the row", func(t *testing.T) {
		gitIn(t, f.repo.Dir, "worktree", "remove", "--force", wt)
		gitIn(t, f.repo.Dir, "branch", "-D", "feat/ext-2")
		testx.WaitUntil(t, waitFor, func() bool { return f.row(t).BranchMissing })
		f.app.Contract(t, gitScenario, "AdeTaskService.Board#missing", []adewire.Branch{f.row(t)}, adoptMask)
	})
}

// The start point of git worktree add sets the row's base; a second worktree adds a row that stacks on
// the first when it starts from its branch.
func TestGitExecBase(t *testing.T) {
	f := newGitFixture(t)
	f.repo.Branch("feat/base", "main")
	first, second := f.newWorktree(t), f.newWorktree(t)

	t.Run("start point sets the base", func(t *testing.T) {
		f.mustGit(t, "git -C "+f.repo.Dir+" worktree add "+first+" -b feat/a feat/base")
		if row := f.row(t); row.Name != "feat/a" || row.Base != "feat/base" {
			t.Fatalf("row = %q on %q, want feat/a on feat/base", row.Name, row.Base)
		}
	})

	t.Run("start on another row stacks", func(t *testing.T) {
		f.mustGit(t, "git -C "+f.repo.Dir+" worktree add "+second+" -b feat/b feat/a")
		var a, b adewire.Branch
		for _, br := range board(t, f.app).Branches {
			if br.TaskID != f.task.ID {
				continue
			}
			switch br.Name {
			case "feat/a":
				a = br
			case "feat/b":
				b = br
			}
		}
		if b.Base != "feat/a" || b.BaseBranchID != a.ID || b.Worktree != second {
			t.Fatalf("feat/b = base %q (%s) at %q, want base feat/a (%s) at %q", b.Base, b.BaseBranchID, b.Worktree, a.ID, second)
		}
	})

	t.Run("unknown start is refused by git and adds no row", func(t *testing.T) {
		out, bad := f.git(t, "git -C "+f.repo.Dir+" worktree add "+f.newWorktree(t)+" -b feat/c nope")
		if !bad && !strings.Contains(out, "exitCode") {
			t.Fatalf("output = %s, want git to refuse the unknown start point", out)
		}
		n := 0
		for _, br := range board(t, f.app).Branches {
			if br.TaskID == f.task.ID {
				n++
			}
		}
		if n != 2 {
			t.Fatalf("task has %d rows, want 2", n)
		}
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

// fieldOrder is the view's field ids in card order, joined by a space.
func fieldOrder(v *execcmd.View) string {
	ids := make([]string, len(v.Fields))
	for i, f := range v.Fields {
		ids[i] = f.ID
	}
	return strings.Join(ids, " ")
}
