package adeflow_test

import (
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/fakehost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// Contract ade-repo-wake: the UI specs ade-v2-timeline.spec.ts and mobile/timeline.spec.ts read it.

const wakeBranch = "feat/api-sup"

type wakeFixture struct {
	*supFixture
	t    *testing.T
	row  model.GitHostChangeRequest
	seen map[string]bool
}

func newWakeFixture(t *testing.T) *wakeFixture {
	t.Helper()
	hold := filepath.Join(t.TempDir(), "hold")
	t.Cleanup(func() { _ = os.WriteFile(hold, nil, 0o644) })
	f := &wakeFixture{t: t, seen: map[string]bool{}}
	f.supFixture = newSupFixture(t, []fakeagent.Action{{WaitFile: hold}},
		flowharness.WithGitHost(fakehost.New()), flowharness.WithoutGh())
	f.app.W.Windows.Add(sessionWindow, 0, nil, func() {})
	gitOut(t, filepath.Join(f.app.Work, "api"), "remote", "set-url", "origin", "https://forge.test/acme/api.git")
	if err := f.app.W.Repos.GitHostChangeRequests.PutSyncState(tuRepoKey,
		model.GitHostSyncState{BackfillComplete: true, SchemaVersion: model.GitHostSchemaVersion}); err != nil {
		t.Fatal(err)
	}
	f.row = model.GitHostChangeRequest{
		Number: 7, HeadRef: wakeBranch, HeadOwner: "acme", BaseRef: "main", State: "open", Title: "Fix login",
		URL: itPR7, UpdatedAt: 1, HeadSha: "a1", ChecksState: "PENDING",
	}
	return f
}

// pr stores an edit of the pull request and runs a watcher pass.
func (f *wakeFixture) pr(edit func(*model.GitHostChangeRequest)) {
	f.t.Helper()
	edit(&f.row)
	f.row.UpdatedAt++
	if _, err := f.app.W.Repos.GitHostChangeRequests.UpsertChangeRequests(tuRepoKey, []model.GitHostChangeRequest{f.row}); err != nil {
		f.t.Fatal(err)
	}
	refresh(f.t, f.app)
}

func (f *wakeFixture) checks(state string) {
	f.pr(func(r *model.GitHostChangeRequest) { r.ChecksState = state })
}

// notices are Kira's messages about the pull request and the base, oldest first.
func (f *wakeFixture) notices() []adewire.TimelineEvent {
	var out []adewire.TimelineEvent
	for _, e := range messageEvents(f.t, f.tlFixture) {
		if e.Request != "" {
			out = append(out, e)
		}
	}
	return out
}

func (f *wakeFixture) requests() string {
	var out []string
	for _, e := range f.notices() {
		out = append(out, e.Request)
	}
	return strings.Join(out, " ")
}

// received waits for the next delivery, confirms it and ends the turn.
func (f *wakeFixture) received(terminalID string) {
	f.t.Helper()
	prompted(f.app, terminalID, waitRefs(f.t, f.app, f.seen))
	turnEnd(f.app, terminalID)
}

func TestRepoWake(t *testing.T) {
	f := newWakeFixture(t)
	l := f.start(t)
	f.pr(func(*model.GitHostChangeRequest) {}) // the baseline: seen with checks running
	prompted(f.app, l.TerminalID)
	turnEnd(f.app, l.TerminalID)

	f.checks("FAILURE")
	ref := waitRefs(t, f.app, f.seen)
	// The file already holds what the message points at.
	doc := stateYAML(t, f.app, f.task.ID, nil)
	if pr, _ := repoRow(doc, "api")["pr"].(map[string]any); pr["checks"] != "failed" {
		t.Fatalf("state.yaml on arrival = %v, want failed checks", pr)
	}
	prompted(f.app, l.TerminalID, ref)
	turnEnd(f.app, l.TerminalID)
	want := "CI failed on api " + wakeBranch + ". See repos[] in state.yaml."
	if got := f.notices(); len(got) != 1 || got[0].Text != want || got[0].To != "orchestrator" {
		t.Fatalf("notices = %+v, want one %q", got, want)
	}
	f.checks("FAILURE") // the same head failing is old news
	if got := f.requests(); got != "ciFailed" {
		t.Fatalf("notices = %q, want one", got)
	}

	// A fix push that fails again, with no pass between seeing it pending.
	f.pr(func(r *model.GitHostChangeRequest) { r.HeadSha = "a2" })
	f.received(l.TerminalID)
	f.checks("SUCCESS")
	f.pr(func(r *model.GitHostChangeRequest) { r.ReviewDecision = "CHANGES_REQUESTED" })
	f.received(l.TerminalID)
	f.pr(func(r *model.GitHostChangeRequest) { r.ReviewDecision = "APPROVED" })
	f.received(l.TerminalID)

	// The branch starts to conflict with its base once the check of the new tips is done.
	wt := branchOf(t, board(t, f.app), f.task.ID, f.repoID).Worktree
	for dir, text := range map[string]string{wt: "mine\n", filepath.Join(f.app.Work, "api"): "theirs\n"} {
		if err := os.WriteFile(filepath.Join(dir, "base.txt"), []byte(text), 0o644); err != nil {
			t.Fatal(err)
		}
		gitOut(t, dir, "commit", "-q", "-am", "change base")
	}
	// The origin is a host this test cannot reach, so the pushed base is moved by hand.
	gitOut(t, filepath.Join(f.app.Work, "api"), "update-ref", "refs/remotes/origin/main", "main")
	testx.WaitUntil(t, waitFor, func() bool {
		refresh(t, f.app)
		return len(f.notices()) == 5
	})
	f.received(l.TerminalID)
	const all = "ciFailed ciFailed changesRequested approved conflicts"
	refresh(t, f.app)
	if got := f.requests(); got != all {
		t.Fatalf("notices = %q", got)
	}
	f.app.Contract(t, "ade-repo-wake", "RepoWake#timeline", f.timeline(t), ktMask)

	// No session: a fact that ends first takes its message along.
	if err := f.app.W.AdeTask.CloseSession(ctx, adewire.CloseSessionArgs{SessionID: l.SessionID}); err != nil {
		t.Fatal(err)
	}
	waitSession(t, f.app, l.SessionID, "stopped")
	f.checks("FAILURE")
	if got := f.requests(); got != all+" ciFailed" {
		t.Fatalf("queued notices = %q", got)
	}
	f.checks("SUCCESS")
	if got := f.requests(); got != all {
		t.Fatalf("notices after passing = %q, want the unsent one gone", got)
	}
	launch := func() briefSession {
		next, err := f.app.W.AdeTask.StartAdHoc(ctx, adewire.StartAdHocArgs{BranchID: f.branch.ID})
		if err != nil {
			t.Fatal(err)
		}
		return openSession(t, f.app, next)
	}
	quiet := launch()
	if got := quiet.input(); strings.Contains(got, "CI failed") {
		t.Fatalf("launch after passing holds the notice:\n%s", got)
	}
	if err := f.app.W.AdeTask.CloseSession(ctx, adewire.CloseSessionArgs{SessionID: quiet.launch.SessionID}); err != nil {
		t.Fatal(err)
	}
	waitSession(t, f.app, quiet.launch.SessionID, "stopped")
	f.checks("FAILURE")
	queued := launch()
	testx.WaitUntil(t, waitFor, func() bool { return strings.Contains(queued.input(), want) })

	// The conflict still stands after a restart, and is old news.
	before := f.requests()
	f.app.Restart()
	refresh(t, f.app)
	if got := f.requests(); got != before {
		t.Fatalf("notices after a restart = %q, was %q", got, before)
	}
}

// input is what this launch's agent was given.
func (s briefSession) input() string {
	args, _ := os.ReadFile(s.stem + ".args")
	return pasteMarks.Replace(string(args)) + "\n" + s.prompt()
}

// A row with its own agent: that agent is told, not the orchestrator.
func TestRepoWakeOwnAgent(t *testing.T) {
	f := newWakeFixture(t)
	f.start(t)
	wt := branchOf(t, board(t, f.app), f.task.ID, f.repoID).Worktree
	if _, err := f.app.W.AdeBoard.LaunchAgent(ctx, f.orch, agentmcp.LaunchAgentArgs{Name: "helper", Worktree: wt}); err != nil {
		t.Fatal(err)
	}
	f.pr(func(*model.GitHostChangeRequest) {})
	f.checks("FAILURE")
	testx.WaitUntil(t, waitFor, func() bool { return len(f.notices()) == 1 })
	if got := f.notices()[0]; got.To != "helper" {
		t.Fatalf("notice = %+v, want it to the row's agent", got)
	}

	// The agent ends before it confirms the notice: the orchestrator gets it.
	running, err := f.app.W.AdeTask.Sessions(ctx)
	if err != nil {
		t.Fatal(err)
	}
	for _, s := range running.Sessions {
		if s.Name != "helper" {
			continue
		}
		if err := f.app.W.AdeTask.CloseSession(ctx, adewire.CloseSessionArgs{SessionID: s.ID}); err != nil {
			t.Fatal(err)
		}
	}
	testx.WaitUntil(t, waitFor, func() bool {
		got := f.notices()
		return len(got) == 1 && got[0].To == "orchestrator"
	})
}
