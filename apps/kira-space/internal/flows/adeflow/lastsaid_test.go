package adeflow_test

import (
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"
	"unicode/utf8"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/shell"
)

var lastSaidMask = flowharness.Mask("id", "agentSessionId", "terminalId", "taskId", "branchId", "stepId", "runId", "resumes", "cwd", "startedAt", "lastActiveAt", "lastToolAt", "lastMessageAt")

// Last said; Contract ade-last-said: tests/ui/ade-v2-last-said.spec.ts and
// tests/mobile/last-said.spec.ts show the stored text.
func TestSessionLastSaid(t *testing.T) {
	dir := t.TempDir()
	hold := filepath.Join(dir, "hold")
	app := flowharness.New(t, flowharness.WithTrackerGrace(time.Second))
	claude(app, map[string][]fakeagent.Action{"*": {{WaitFile: hold}}})
	t.Cleanup(func() { _ = os.WriteFile(hold, nil, 0o644) })
	repo, _ := cloneWithMain(app, filepath.Join(app.Work, "api"))
	rec := importRepo(t, app, repo.Dir)
	app.WindowMgr.OpenWindow(shell.WindowRecord{Key: sessionWindow})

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

	// stop posts one hook body and returns the answer of Sessions with whether a push fired.
	stop := func(payload string) (adewire.Session, adewire.SessionsResult, bool) {
		mark := app.Events.Mark()
		hook(t, app, launch.TerminalID, payload)
		pushed := len(app.Events.Since(mark, adewire.ChannelSessions)) > 0
		res, err := app.W.AdeTask.Sessions(ctx)
		if err != nil {
			t.Fatal(err)
		}
		return sessionByID(t, app, launch.SessionID), res, pushed
	}
	column := func() (text string) {
		if err := app.DB().QueryRow("SELECT last_message FROM ade_sessions WHERE id = ?", launch.SessionID).Scan(&text); err != nil {
			t.Fatal(err)
		}
		return text
	}

	first := "Fixed the cache key.\nTests pass."
	s, res, pushed := stop(`{"hook_event_name":"Stop","session_id":"s1","last_assistant_message":"Fixed the cache key.\nTests pass.","background_tasks":[]}`)
	if !pushed || s.LastMessage != first || s.LastMessageAt == 0 {
		t.Fatalf("after Stop: pushed %v, session %+v, want text %q", pushed, s, first)
	}
	app.Contract(t, "ade-last-said", "AdeTaskService.Sessions#first", res, lastSaidMask)

	// Subagent, suggested reply and recap stops carry an agent_id and never replace the text.
	var res2 adewire.SessionsResult
	for _, payload := range []string{
		`{"hook_event_name":"SubagentStop","session_id":"s1","agent_id":"a1","agent_type":"general-purpose","last_assistant_message":"Found 3 callers.","background_tasks":[]}`,
		`{"hook_event_name":"SubagentStop","session_id":"s1","agent_id":"p1","last_assistant_message":"Run the tests next?","background_tasks":[]}`,
		`{"hook_event_name":"Stop","session_id":"s1","agent_id":"f1","last_assistant_message":"Recap: fixed the cache key.","background_tasks":[]}`,
	} {
		s, res2, _ = stop(payload)
		if s.LastMessage != first || column() != first {
			t.Fatalf("after %s: session %q, column %q, want %q kept", payload, s.LastMessage, column(), first)
		}
	}
	app.Contract(t, "ade-last-said", "AdeTaskService.Sessions#subagent", res2, lastSaidMask)

	waiting := "Waiting on the build."
	s, res, pushed = stop(`{"hook_event_name":"Stop","session_id":"s1","last_assistant_message":"Waiting on the build.","background_tasks":[{"id":"b1","type":"shell","status":"running"}]}`)
	if !pushed || s.LastMessage != waiting {
		t.Fatalf("after Stop with a background task: pushed %v, session %+v, want %q", pushed, s, waiting)
	}
	app.Contract(t, "ade-last-said", "AdeTaskService.Sessions#replaced", res, lastSaidMask)

	// An empty message (interrupted turn, older CLI) keeps the previous text.
	s, _, _ = stop(`{"hook_event_name":"Stop","session_id":"s1","last_assistant_message":"","background_tasks":[]}`)
	if s.LastMessage != waiting {
		t.Fatalf("after empty Stop: %q, want %q kept", s.LastMessage, waiting)
	}

	read := func() adewire.SessionLastMessageResult {
		got, err := app.W.AdeTask.SessionLastMessage(ctx, adewire.SessionLastMessageArgs{SessionID: launch.SessionID})
		if err != nil {
			t.Fatal(err)
		}
		return got
	}
	say := func(text string) (adewire.Session, adewire.SessionsResult) {
		raw, err := json.Marshal(text)
		if err != nil {
			t.Fatal(err)
		}
		s, res, _ := stop(`{"hook_event_name":"Stop","session_id":"s1","last_assistant_message":` + string(raw) + `,"background_tasks":[]}`)
		return s, res
	}
	excerptOf := func(s adewire.Session, reply string) {
		if len(s.LastMessage) > 200 || !strings.HasSuffix(s.LastMessage, "…") || !strings.HasPrefix(reply, strings.TrimSuffix(s.LastMessage, "…")) {
			t.Fatalf("after a long Stop: %q (%d bytes), want a prefix of the text ending in an ellipsis", s.LastMessage, len(s.LastMessage))
		}
	}

	// A reply past 200 bytes: the list carries an excerpt, the read the whole text.
	var lines []string
	for i := 1; i < 40; i++ {
		lines = append(lines, fmt.Sprintf("Line %d: the café build passes, word for word €%d.", i, i))
	}
	long := strings.Join(append(lines, "Line 40: done."), "\n")
	s, res = say(long)
	excerptOf(s, long)
	app.Contract(t, "ade-last-said", "AdeTaskService.Sessions#long", res, lastSaidMask)
	whole := read()
	if whole.Text != long || whole.Cut || whole.At != s.LastMessageAt {
		t.Fatalf("SessionLastMessage = %+v, want the whole reply at %d", whole, s.LastMessageAt)
	}
	app.Contract(t, "ade-last-said", "AdeTaskService.SessionLastMessage#long", whole, flowharness.Mask("at"))

	// A reply past the stored bound is cut and says so.
	huge := strings.Repeat("€ word ", 8000)
	s, _ = say(huge)
	excerptOf(s, huge)
	if got := read(); !got.Cut || len(got.Text) > 32<<10 || !utf8.ValidString(got.Text) || !strings.HasPrefix(huge, strings.TrimSuffix(got.Text, "…")) {
		t.Fatalf("SessionLastMessage of %d bytes: cut %v, %d bytes", len(huge), got.Cut, len(got.Text))
	}

	say(waiting)
	if got := read(); got.Text != waiting || got.Cut {
		t.Fatalf("SessionLastMessage after a replace = %+v, want %q", got, waiting)
	}
	if _, err := app.W.AdeTask.SessionLastMessage(ctx, adewire.SessionLastMessageArgs{SessionID: "nope"}); err == nil {
		t.Fatal("SessionLastMessage of an unknown session: want not found")
	}

	// The text outlives the session and an app restart.
	if err := os.WriteFile(hold, nil, 0o644); err != nil {
		t.Fatal(err)
	}
	waitSession(t, app, launch.SessionID, "stopped")
	app.Restart()
	if s := sessionByID(t, app, launch.SessionID); s.LastMessage != waiting || s.State != "stopped" {
		t.Fatalf("after restart: %+v, want stopped with %q", s, waiting)
	}
	if got := column(); got != waiting {
		t.Fatalf("last_message column %q, want %q", got, waiting)
	}
	if got := read(); got.Text != waiting {
		t.Fatalf("SessionLastMessage after restart = %+v, want %q", got, waiting)
	}
}
