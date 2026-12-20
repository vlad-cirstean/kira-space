package adeflow_test

import (
	"encoding/base64"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/appevent"
	"github.com/kirathecat/kira-studio/internal/flowtest"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/shell"
	"github.com/kirathecat/kira-studio/internal/terminal"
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
	app.WindowMgr.OpenWindow(shell.WindowRecord{Key: sessionWindow})

	launch, err := app.W.AdeTask.StartTask(ctx, adewire.StartTaskArgs{TaskID: f.taskID})
	if err != nil {
		t.Fatal(err)
	}
	openLaunch(t, app, launch)
	waitSession(t, app, launch.SessionID, "running")
	id := launch.TerminalID
	reg := app.W.TermRegistry
	term := app.W.Terminal

	typed := func(text string) {
		t.Helper()
		if err := term.Write(terminal.WriteArgs{TerminalID: id, Data: base64.StdEncoding.EncodeToString([]byte(text))}); err != nil {
			t.Fatal(err)
		}
	}
	waitHeld := func(text string) {
		t.Helper()
		testx.WaitUntil(t, waitFor, func() bool { return strings.Contains(string(reg.HeldOutput(id)), text) })
	}
	ownerIs := func(want string) {
		t.Helper()
		if w, ok := reg.WindowOf(id); !ok || w != want {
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
			BranchID: br.ID, WindowKey: sessionWindow,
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
		testx.WaitUntil(t, waitFor, func() bool { return strings.Contains(outputSince(app, mark, window, id), text) })
		for _, ev := range app.Events.Since(mark, appevent.ChannelTerminal) {
			if ev.Window != window {
				t.Fatalf("output event to %q, want only %q", ev.Window, window)
			}
		}
	}
	dropReviewRow := func() {
		t.Helper()
		if _, err := app.DB().Exec(`DELETE FROM windows WHERE key IN (SELECT window_key FROM ade_review_windows)`); err != nil {
			t.Fatal(err)
		}
	}
	lastOpened := func() string { return app.WindowMgr.Opened[len(app.WindowMgr.Opened)-1].Key }
	arrivalMask := flowharness.Mask("terminalId", "cwd")

	ownerIs(sessionWindow)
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
	app.Contract(t, reviewAgentScenario, "args:AdeTaskService.ReturnReviewAgent", back, arrivalMask, flowharness.Mask("windowKey"))
	if err := app.W.AdeTask.ReturnReviewAgent(ctx, back); err != nil {
		t.Fatal(err)
	}
	ownerIs(sessionWindow)
	home := take(sessionWindow)
	if home == nil || home.Terminal == nil || home.Terminal.Snapshot != "screen of held-back" {
		t.Fatalf("home arrival = %+v, want the snapshot back", home)
	}
	adopt(sessionWindow, "held-back")
	onlyTo(sessionWindow, "live-2")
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
	app.CloseWindow(review)
	ownerIs(sessionWindow)
	if a := take(sessionWindow); a == nil || a.TerminalID != id || a.Terminal != nil {
		t.Fatalf("close fallback arrival = %+v, want the terminal without a screen", a)
	}
	adopt(sessionWindow, "")
	onlyTo(sessionWindow, "live-3")

	// With the home window gone too, the agent waits unowned for any window to claim it.
	dropReviewRow()
	res = open(prepare("held-away"))
	if !res.Opened || !res.AgentMoved {
		t.Fatalf("third open = %+v, want a new window with the agent", res)
	}
	review = lastOpened()
	app.CloseWindow(sessionWindow)
	app.CloseWindow(review)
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
	if w, ok := reg.WindowOf(id); !ok || w != "w-late" {
		t.Fatalf("WindowOf = %q, %v, want the claimant untouched", w, ok)
	}

	// An orchestrator started inside the review window has no moved-in home; closing the window
	// without a flush still hands it to the window that opened the review.
	app.CloseWindow(lastOpened())
	dropReviewRow()
	app.WindowMgr.OpenWindow(shell.WindowRecord{Key: sessionWindow})
	if res, err = app.W.AdeTask.OpenReviewWindow(ctx, bridge.OpenReviewWindowArgs{BranchID: br.ID, WindowKey: sessionWindow}); err != nil || !res.Opened {
		t.Fatalf("open for start = %+v, %v, want opened", res, err)
	}
	review = lastOpened()
	if !reg.Reown(id, "w-late", review) {
		t.Fatal("Reown into the review window failed")
	}
	app.CloseWindow(review)
	ownerIs(sessionWindow)
}

// outputSince is the terminal output window received for id after mark.
func outputSince(app *flowharness.App, mark int, window, id string) string {
	var sb strings.Builder
	for _, ev := range app.Events.Since(mark, appevent.ChannelTerminal) {
		e, ok := ev.Data.(terminal.Event)
		if !ok || e.TerminalID != id || ev.Window != window {
			continue
		}
		raw, _ := base64.StdEncoding.DecodeString(e.Data)
		sb.Write(raw)
	}
	return sb.String()
}
