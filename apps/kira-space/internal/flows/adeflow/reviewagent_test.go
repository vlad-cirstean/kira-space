package adeflow_test

import (
	"database/sql"
	"encoding/base64"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/terminal"
	"github.com/kirathecat/kira-studio/internal/appevent"
	"github.com/kirathecat/kira-studio/internal/flowtest"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
)

const reviewAgentScenario = "ade-review-agent"

// The orchestrator's terminal follows the review window: out on open, back on close, and never
// lost when the window dies before handing it back. Contract ade-review-agent:
// tests/ui/ade-v2-review-agent.spec.ts asserts the same results from the renderer's side.
func TestReviewWindowAgentTransfer(t *testing.T) {
	f, br := doneFixture(t, "feat/api-agent")
	app := f.app
	hold := filepath.Join(t.TempDir(), "hold")
	claude(app, map[string][]fakeagent.Action{"*": {{WaitFile: hold}, {Name: "sleep"}}})
	t.Cleanup(func() { _ = os.WriteFile(hold, nil, 0o644) })
	// The first window stays open: the last one open only hides on close.
	home := app.OpenWindow(t)

	launch, err := app.W.AdeTask.StartTask(ctx, adewire.StartTaskArgs{TaskID: f.taskID})
	if err != nil {
		t.Fatal(err)
	}
	app.OpenAgent(t, terminal.OpenArgs{
		TerminalID: launch.TerminalID, Cwd: launch.Cwd, Cols: 100, Rows: 30, WindowKey: home,
		Command: launch.Command, LaunchKind: terminal.LaunchKindAgent,
	})
	waitSession(t, app, launch.SessionID, "running")
	id := launch.TerminalID
	held := func(id string) (string, bool, []byte) {
		t.Helper()
		res, err := app.Test.Terminal(ctx, testseam.TerminalArgs{TerminalID: id})
		if err != nil {
			t.Fatal(err)
		}
		return res.WindowKey, res.Found, res.Held
	}
	term := app.W.Terminal

	typed := func(text string) {
		t.Helper()
		if err := term.Write(terminal.WriteArgs{TerminalID: id, Data: base64.StdEncoding.EncodeToString([]byte(text))}); err != nil {
			t.Fatal(err)
		}
	}
	waitHeld := func(text string) {
		t.Helper()
		testx.WaitUntil(t, waitFor, func() bool {
			_, _, out := held(id)
			return strings.Contains(string(out), text)
		})
	}
	ownerIs := func(want string) {
		t.Helper()
		if w, ok, _ := held(id); !ok || w != want {
			t.Fatalf("WindowOf = %q, %v, want %q", w, ok, want)
		}
	}
	// prepare is the renderer's move prologue: hold, then the snapshot it serializes.
	prepare := func(text string) *bridge.TabTerminal {
		t.Helper()
		if h, err := term.Hold(terminal.HoldArgs{TerminalID: id}); err != nil || !h.Live {
			t.Fatalf("Hold = %+v, %v, want live", h, err)
		}
		typed(text)
		waitHeld(text)
		return &bridge.TabTerminal{Snapshot: "screen of " + text, Cols: 100, Rows: 30, Status: "running", Shell: "/bin/sh"}
	}
	open := func(shot *bridge.TabTerminal) bridge.ReviewWindowResult {
		t.Helper()
		res, err := app.W.AdeTask.OpenReviewWindow(ctx, bridge.OpenReviewWindowArgs{
			BranchID: br.ID, WindowKey: home,
			Agent: &bridge.ReviewAgentMove{SessionID: launch.SessionID, TerminalID: id, Terminal: shot},
		})
		if err != nil {
			t.Fatal(err)
		}
		return res
	}
	take := func(window string) *bridge.ReviewAgentArrival {
		t.Helper()
		a, err := app.W.AdeTask.ReviewAgentTake(ctx, adewire.WindowKeyArgs{WindowKey: window})
		if err != nil {
			t.Fatal(err)
		}
		return a
	}
	adopt := func(window, want string) {
		t.Helper()
		res, err := term.Adopt(terminal.AdoptArgs{TerminalID: id, WindowKey: window})
		if err != nil {
			t.Fatal(err)
		}
		raw, _ := base64.StdEncoding.DecodeString(res.Data)
		if !strings.Contains(string(raw), want) {
			t.Fatalf("Adopt replayed %q, want %q held before it", raw, want)
		}
	}
	// onlyTo asserts new output reaches window and no other.
	onlyTo := func(window, text string) {
		t.Helper()
		mark := app.Events.Mark()
		typed(text)
		testx.WaitUntil(t, waitFor, func() bool { return strings.Contains(outputSince(t, app, mark, window, id), text) })
		for _, ev := range app.Events.Since(mark, appevent.ChannelTerminal) {
			if ev.Window != window {
				t.Fatalf("output event to %q, want only %q", ev.Window, window)
			}
		}
	}
	// dropReviewRow checks the closed review window left no row behind.
	dropReviewRow := func() {
		t.Helper()
		testx.WaitUntil(t, waitFor, func() bool {
			var rows int
			app.ReadDB(func(db *sql.DB) {
				if err := db.QueryRow(`SELECT count(*) FROM windows WHERE key IN (SELECT window_key FROM ade_review_windows)`).Scan(&rows); err != nil {
					t.Fatal(err)
				}
			})
			return rows == 0
		})
	}
	lastOpened := func() string {
		opened := app.WindowMgr.Log().Opened
		return opened[len(opened)-1].Key
	}
	arrivalMask := flowtest.Mask("terminalId", "cwd")

	ownerIs(home)
	res := open(prepare("held-out"))
	if !res.Opened || !res.AgentMoved {
		t.Fatalf("open = %+v, want opened with the agent", res)
	}
	app.Contract(t, reviewAgentScenario, "AdeTaskService.OpenReviewWindow#agent", res)
	review := lastOpened()
	ownerIs(review)
	arrival := take(review)
	if arrival == nil || arrival.TerminalID != id || arrival.Cwd == "" || arrival.Terminal == nil || arrival.Terminal.Snapshot != "screen of held-out" {
		t.Fatalf("arrival = %+v, want the terminal, its cwd and the snapshot", arrival)
	}
	app.Contract(t, reviewAgentScenario, "AdeTaskService.ReviewAgentTake", arrival, arrivalMask)
	if again := take(review); again != nil {
		t.Fatalf("second take = %+v, want none", again)
	}
	adopt(review, "held-out")
	onlyTo(review, "live-1")

	// Back with a flush: the screen travels to the window the agent came from.
	shot := prepare("held-back")
	back := bridge.ReturnReviewAgentArgs{WindowKey: review, TerminalID: id, Terminal: shot}
	app.Contract(t, reviewAgentScenario, "args:AdeTaskService.ReturnReviewAgent", back, arrivalMask, flowtest.Mask("windowKey"))
	if err := app.W.AdeTask.ReturnReviewAgent(ctx, back); err != nil {
		t.Fatal(err)
	}
	ownerIs(home)
	arrived := take(home)
	if arrived == nil || arrived.Terminal == nil || arrived.Terminal.Snapshot != "screen of held-back" {
		t.Fatalf("home arrival = %+v, want the snapshot back", arrived)
	}
	adopt(home, "held-back")
	onlyTo(home, "live-2")
	if err := app.W.AdeTask.ReturnReviewAgent(ctx, bridge.ReturnReviewAgentArgs{WindowKey: review, TerminalID: id}); errCode(err) != "E_CONTRACT" {
		t.Fatalf("return of a terminal the window does not own = %v, want E_CONTRACT", err)
	}

	// An open review window takes the agent again and rings its doorbell.
	// Closing it without a flush still returns the agent, without a screen.
	mark := app.Events.Mark()
	res = open(prepare("held-again"))
	if res.Opened || !res.AgentMoved {
		t.Fatalf("second open = %+v, want a focus with the agent", res)
	}
	app.Events.WaitAfter(t, mark, adewire.ChannelReviewAgent, func(ev flowtest.Event) bool { return ev.Window == review }, waitFor)
	ownerIs(review)
	if a := take(review); a == nil || a.Terminal == nil {
		t.Fatalf("existing window arrival = %+v, want the snapshot", a)
	}
	adopt(review, "held-again")
	app.WindowMgr.Close(t, review)
	ownerIs(home)
	if a := take(home); a == nil || a.TerminalID != id || a.Terminal != nil {
		t.Fatalf("close fallback arrival = %+v, want the terminal without a screen", a)
	}
	adopt(home, "")
	onlyTo(home, "live-3")

	// With the home window gone too, the agent waits unowned for any window to claim it.
	dropReviewRow()
	res = open(prepare("held-away"))
	if !res.Opened || !res.AgentMoved {
		t.Fatalf("third open = %+v, want a new window with the agent", res)
	}
	review = lastOpened()
	app.WindowMgr.Close(t, home)
	app.WindowMgr.Close(t, review)
	ownerIs("")
	claimed, err := term.Claim(terminal.AdoptArgs{TerminalID: id, WindowKey: "w-late"})
	if err != nil {
		t.Fatalf("Claim of the waiting agent: %v", err)
	}
	if raw, _ := base64.StdEncoding.DecodeString(claimed.Data); !strings.Contains(string(raw), "held-away") {
		t.Fatalf("claim replayed %q, want the output held while it waited", raw)
	}

	// No running orchestrator: the window opens, nothing moves.
	dropReviewRow()
	res, err = app.W.AdeTask.OpenReviewWindow(ctx, bridge.OpenReviewWindowArgs{
		BranchID: br.ID, WindowKey: "w-late", Agent: &bridge.ReviewAgentMove{SessionID: "gone", TerminalID: "gone"},
	})
	if err != nil || !res.Opened || res.AgentMoved {
		t.Fatalf("open without an orchestrator = %+v, %v, want opened and nothing moved", res, err)
	}
	app.Contract(t, reviewAgentScenario, "AdeTaskService.OpenReviewWindow#none", res)
	if w, ok, _ := held(id); !ok || w != "w-late" {
		t.Fatalf("WindowOf = %q, %v, want the claimant untouched", w, ok)
	}

	// An orchestrator started inside the review window has no moved-in home; closing the window
	// without a flush still hands it to the window that opened the review.
	app.WindowMgr.Close(t, lastOpened())
	dropReviewRow()
	home = app.OpenWindow(t)
	if res, err = app.W.AdeTask.OpenReviewWindow(ctx, bridge.OpenReviewWindowArgs{BranchID: br.ID, WindowKey: home}); err != nil || !res.Opened {
		t.Fatalf("open for start = %+v, %v, want opened", res, err)
	}
	review = lastOpened()
	const startedID = "orchestrator-in-review"
	if _, err := term.Open(terminal.OpenArgs{
		TerminalID: startedID, Cwd: launch.Cwd, Cols: 100, Rows: 30, WindowKey: review,
		Command: launch.Command, LaunchKind: terminal.LaunchKindAgent,
	}); err != nil {
		t.Log(err)
		t.Fatal("Reown into the review window failed")
	}
	app.WindowMgr.Close(t, review)
	if w, ok, _ := held(startedID); !ok || w != home {
		t.Fatalf("WindowOf = %q, %v, want %q", w, ok, home)
	}
}

// outputSince is the terminal output window received for id after mark.
func outputSince(t *testing.T, app *wireapp.App, mark int, window, id string) string {
	t.Helper()
	var sb strings.Builder
	for _, ev := range app.Events.Since(mark, appevent.ChannelTerminal) {
		var e terminal.Event
		ev.Decode(t, &e)
		if e.TerminalID != id || ev.Window != window {
			continue
		}
		raw, _ := base64.StdEncoding.DecodeString(e.Data)
		sb.Write(raw)
	}
	return sb.String()
}
