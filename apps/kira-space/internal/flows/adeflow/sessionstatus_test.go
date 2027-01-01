package adeflow_test

import (
	"database/sql"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/internal/flowtest"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
)

func unseenAt(t *testing.T, app *wireapp.App, id string) int64 {
	t.Helper()
	var at int64
	app.ReadDB(func(db *sql.DB) {
		if err := db.QueryRow("SELECT unseen_at FROM ade_sessions WHERE id = ?", id).Scan(&at); err != nil {
			t.Fatal(err)
		}
	})
	return at
}

var statusMask = flowtest.Mask("id", "agentSessionId", "terminalId", "taskId", "branchId", "stepId", "runId", "resumes", "cwd", "startedAt", "lastActiveAt", "lastMessageAt")

// session status; Contract ade-session-status: tests/ui/ade-v2-session-status.spec.ts reads the
// list after each Stop and the view.
func TestSessionStatusBackgroundAndUnseen(t *testing.T) {
	dir := t.TempDir()
	flag := func(n string) string { return filepath.Join(dir, n) }
	app := wireapp.New(t, wireapp.WithTrackerGrace(time.Second))
	// Call 1 is the interactive session; call 2 a finishing run; call 3 a run held until stopped.
	claude(app, map[string][]fakeagent.Action{"*": {
		{WaitFile: flag("tui")}, {Name: "done"}, {WaitFile: flag("run")},
	}})
	t.Cleanup(func() {
		for _, n := range []string{"tui", "run"} {
			_ = os.WriteFile(flag(n), nil, 0o644)
		}
	})
	repo, _ := app.CloneWithMain(filepath.Join(app.Work, "api"))
	rec := app.ImportRepo(t, repo.Dir)

	task := createTask(t, app, "Tidy docs", rec.ID)
	row := branchOf(t, board(t, app), task.ID, rec.ID)
	br, err := app.W.AdeTask.SetTaskBranch(ctx, adewire.SetTaskBranchArgs{BranchID: row.ID, Name: "feat/api-docs"})
	if err != nil {
		t.Fatal(err)
	}
	launch, err := app.W.AdeTask.StartAdHoc(ctx, adewire.StartAdHocArgs{BranchID: br.ID})
	if err != nil {
		t.Fatal(err)
	}
	openLaunch(t, app, launch)
	waitSession(t, app, launch.SessionID, "running")

	raw, err := os.ReadFile(filepath.Join("testdata", "background-hooks.jsonl"))
	if err != nil {
		t.Fatal(err)
	}
	lines := strings.Split(strings.TrimSpace(string(raw)), "\n")
	// send pipes fixture lines first..last (1-based) and returns the sessions events seen.
	send := func(first, last int) (mark int) {
		mark = app.Events.Mark()
		for _, l := range lines[first-1 : last] {
			hook(t, app, launch.TerminalID, l)
		}
		return mark
	}
	changed := func(mark int) bool { return len(app.Events.Since(mark, adewire.ChannelSessions)) > 0 }

	// Lines 1 to 6: a turn starting a background shell and a subagent; no count yet.
	send(1, 6)
	if s := sessionByID(t, app, launch.SessionID); s.Background != 0 || s.Unseen {
		t.Fatalf("mid turn: background %d unseen %v, want 0 false", s.Background, s.Unseen)
	}

	mark := send(7, 7)
	if !changed(mark) {
		t.Fatal("no sessions event when the background count rose to 2")
	}
	res, err := app.W.AdeTask.Sessions(ctx)
	if err != nil {
		t.Fatal(err)
	}
	if s := sessionByID(t, app, launch.SessionID); s.Background != 2 || s.Unseen {
		t.Fatalf("after first Stop: background %d unseen %v, want 2 false", s.Background, s.Unseen)
	}
	app.Contract(t, "ade-session-status", "AdeTaskService.Sessions#background", res, statusMask)
	for _, ev := range app.Events.Since(mark, bridge.ChannelAgentEvent) {
		var got struct{ Event string }
		ev.Decode(t, &got)
		if got.Event == "Stop" {
			app.ContractEvent(t, "ade-session-status", ev, flowtest.Mask("terminalId"))
		}
	}

	// Lines 8 to 10: subagent tool hooks never move the count; SubagentStop drops one.
	mark = send(8, 9)
	if changed(mark) || sessionByID(t, app, launch.SessionID).Background != 2 {
		t.Fatal("a subagent tool hook changed the background count")
	}
	mark = send(10, 10)
	if !changed(mark) {
		t.Fatal("no sessions event when the background count fell to 1")
	}
	if s := sessionByID(t, app, launch.SessionID); s.Background != 1 || s.Unseen {
		t.Fatalf("after SubagentStop: background %d unseen %v, want 1 false", s.Background, s.Unseen)
	}

	send(11, 12)
	if s := sessionByID(t, app, launch.SessionID); s.Background != 1 || s.Unseen {
		t.Fatalf("after second Stop: background %d unseen %v, want 1 false", s.Background, s.Unseen)
	}

	// Lines 13 and 14: the last Stop lists nothing: finished and unviewed.
	mark = send(13, 14)
	if !changed(mark) {
		t.Fatal("no sessions event when the session finished")
	}
	res, err = app.W.AdeTask.Sessions(ctx)
	if err != nil {
		t.Fatal(err)
	}
	if s := sessionByID(t, app, launch.SessionID); s.Background != 0 || !s.Unseen {
		t.Fatalf("after last Stop: background %d unseen %v, want 0 true", s.Background, s.Unseen)
	}
	if unseenAt(t, app, launch.SessionID) == 0 {
		t.Fatal("unseen_at not persisted")
	}
	app.Contract(t, "ade-session-status", "AdeTaskService.Sessions#unseen", res, statusMask)

	mark = app.Events.Mark()
	changedRow, err := app.W.AdeTask.MarkSessionSeen(ctx, adewire.MarkSessionSeenArgs{SessionID: launch.SessionID})
	if err != nil || !changedRow {
		t.Fatalf("MarkSessionSeen = %v, %v, want true", changedRow, err)
	}
	if !changed(mark) {
		t.Fatal("no sessions event when the session was marked seen")
	}
	res, err = app.W.AdeTask.Sessions(ctx)
	if err != nil {
		t.Fatal(err)
	}
	if sessionByID(t, app, launch.SessionID).Unseen || unseenAt(t, app, launch.SessionID) != 0 {
		t.Fatal("session still unseen after MarkSessionSeen")
	}
	app.Contract(t, "ade-session-status", "AdeTaskService.Sessions#seen", res, statusMask)
	if again, err := app.W.AdeTask.MarkSessionSeen(ctx, adewire.MarkSessionSeenArgs{SessionID: launch.SessionID}); err != nil || again {
		t.Fatalf("second MarkSessionSeen = %v, %v, want false", again, err)
	}

	// A session that finishes is unseen; one the user closes is not.
	_, finished := app.StartAgent(t, "Fix login", rec.ID, "feat/api-login")
	waitSession(t, app, finished.SessionID, "stopped")
	_, held := app.StartAgent(t, "Add search", rec.ID, "feat/api-search")
	waitSession(t, app, held.SessionID, "running")
	if err := app.W.AdeTask.CloseSession(ctx, adewire.CloseSessionArgs{SessionID: held.SessionID}); err != nil {
		t.Fatal(err)
	}
	if s := waitSession(t, app, held.SessionID, "stopped"); s.Unseen {
		t.Fatalf("user-closed session %+v, want seen", s)
	}
}
