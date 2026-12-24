package promptflow_test

import (
	"errors"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeclock"
	"github.com/kirathecat/kira-studio/internal/flowtest/notifysink"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/prompts"
	"github.com/kirathecat/kira-studio/internal/scriptruns"
	"github.com/kirathecat/kira-studio/internal/scripts"
	"github.com/kirathecat/kira-studio/internal/testx"
)

const wait = 20 * time.Second

var start = time.Date(2030, 1, 7, 8, 59, 30, 0, time.UTC)

func newApp(t *testing.T) (*flowharness.App, *notifysink.Sink, *fakeclock.Clock) {
	t.Helper()
	clock := fakeclock.New(start)
	app := flowharness.New(t, flowharness.WithClock(clock))
	sink := notifysink.New()
	app.W.Prompts.SetSink(sink)
	return app, sink, clock
}

// advance waits for the scheduler loop to sleep, then moves the clock.
func advance(t *testing.T, clock *fakeclock.Clock, d time.Duration) {
	t.Helper()
	if !clock.BlockUntil(1, wait) {
		t.Fatal("the scheduler never armed a timer")
	}
	clock.Advance(d)
}

func addWindow(app *flowharness.App, key string, order int) {
	app.W.Windows.Add(key, order, nil, func() {})
}

func code(err error) string {
	var ie *ipcerr.Error
	if errors.As(err, &ie) {
		return ie.Code
	}
	return ""
}

// listed waits until the router lists exactly n prompts of kind and returns them.
func listed(t *testing.T, app *flowharness.App, kind prompts.Kind, n int) []prompts.Routed {
	t.Helper()
	var got []prompts.Routed
	testx.WaitUntil(t, wait, func() bool {
		got = got[:0]
		all, err := app.W.PromptsSvc.List()
		if err != nil {
			t.Fatal(err)
		}
		for _, p := range all {
			if p.Kind == kind {
				got = append(got, p)
			}
		}
		return len(got) == n
	})
	return got
}

func count(t *testing.T, app *flowharness.App, kind prompts.Kind) int {
	t.Helper()
	all, err := app.W.PromptsSvc.List()
	if err != nil {
		t.Fatal(err)
	}
	n := 0
	for _, p := range all {
		if p.Kind == kind {
			n++
		}
	}
	return n
}

func target(t *testing.T, app *flowharness.App, id string) string {
	t.Helper()
	all, err := app.W.PromptsSvc.List()
	if err != nil {
		t.Fatal(err)
	}
	for _, p := range all {
		if p.ID == id {
			return p.Target
		}
	}
	t.Fatalf("prompt %q not listed", id)
	return ""
}

func confirmScript(t *testing.T, app *flowharness.App, name string) scripts.CustomScript {
	t.Helper()
	rec, err := app.W.CustomScripts.Create(bridge.CustomScriptsCreateArgs{Fields: scripts.CustomScriptFields{
		Name: name, Kind: scripts.KindScript, Command: "echo hi", Color: "blue",
		Schedule: &scripts.Schedule{Cron: "* * * * *", Timezone: "UTC", Enabled: true, Confirm: true},
	}})
	if err != nil {
		t.Fatal(err)
	}
	return rec
}

func TestScheduleConfirmRoutes(t *testing.T) {
	app, sink, clock := newApp(t)
	addWindow(app, "b", 0)
	addWindow(app, "a", 1)
	if key, err := app.W.PromptsSvc.MainWindow(); err != nil || key != "b" {
		t.Fatalf("MainWindow = %q, %v; want b", key, err)
	}

	// The first script waits after 09:00; at 09:01 it is skipped and the second waits.
	confirmScript(t, app, "first")
	advance(t, clock, 30*time.Second)
	listed(t, app, prompts.KindSchedule, 1)
	confirmScript(t, app, "second")
	// A created script joins the scheduler loop asynchronously; advance a minute at a time until it
	// waits.
	for range 4 {
		if count(t, app, prompts.KindSchedule) == 2 {
			break
		}
		advance(t, clock, time.Minute)
		deadline := time.Now().Add(time.Second)
		for count(t, app, prompts.KindSchedule) < 2 && time.Now().Before(deadline) {
			time.Sleep(10 * time.Millisecond)
		}
	}
	entries := listed(t, app, prompts.KindSchedule, 2)
	for _, e := range entries {
		if e.Target != "b" {
			t.Fatalf("%s targets %q, want b", e.ID, e.Target)
		}
	}
	app.Contract(t, "prompts-route", "PromptsService.List#two-waiting", entries, flowharness.Mask("createdAt"))
	note, ok := sink.Shown("prompt:schedule")
	if !ok || note.Title != "2 scripts wait for confirmation" {
		t.Fatalf("shown note = %+v, %v; want the count title", note, ok)
	}

	first := entries[0].ID
	app.W.Windows.RemoveAndCount("b")
	if got := target(t, app, first); got != "a" {
		t.Fatalf("after b closed, target = %q, want a", got)
	}
	app.W.Windows.RemoveAndCount("a")
	if got := target(t, app, first); got != "" {
		t.Fatalf("with no window, target = %q, want queued", got)
	}
	addWindow(app, "c", 2)
	if got := target(t, app, first); got != "c" {
		t.Fatalf("after c opened, target = %q, want c", got)
	}

	addWindow(app, "d", 3)
	if err := app.W.PromptsSvc.Claim(prompts.ClaimArgs{ID: first, WindowKey: "d"}); err != nil {
		t.Fatal(err)
	}
	if got := target(t, app, first); got != "d" {
		t.Fatalf("claimed target = %q, want d", got)
	}
	if err := app.W.PromptsSvc.Claim(prompts.ClaimArgs{ID: "schedule:nope", WindowKey: "d"}); code(err) != "E_NOT_FOUND" {
		t.Fatalf("claim of an unknown id = %v, want E_NOT_FOUND", err)
	}

	// Answering one run withdraws its popup; the other keeps the kind's note with its own title.
	ref := entries[0].Ref
	pv, err := app.W.ScriptRuns.SchedulePreview(scriptruns.ScheduleArgs{ScriptID: runScript(t, app, ref)})
	if err != nil {
		t.Fatal(err)
	}
	if _, err := app.W.ScriptRuns.ConfirmAccept(scriptruns.ConfirmArgs{RunID: ref, Hash: pv.Hash}); err != nil {
		t.Fatal(err)
	}
	listed(t, app, prompts.KindSchedule, 1)
	if _, ok := sink.Shown("prompt:schedule"); !ok {
		t.Fatal("the note vanished while one run still waits")
	}
	if err := app.W.ScriptRuns.ConfirmDecline(scriptruns.IDArgs{ID: entries[1].Ref}); err != nil {
		t.Fatal(err)
	}
	listed(t, app, prompts.KindSchedule, 0)
	testx.WaitUntil(t, wait, func() bool { _, ok := sink.Shown("prompt:schedule"); return !ok })
}

func runScript(t *testing.T, app *flowharness.App, runID string) string {
	t.Helper()
	runs, err := app.W.ScriptRuns.List(scriptruns.ListArgs{Limit: 50})
	if err != nil {
		t.Fatal(err)
	}
	for _, r := range runs {
		if r.ID == runID {
			return r.ScriptID
		}
	}
	t.Fatalf("run %q not found", runID)
	return ""
}

func TestUpdatePrompt(t *testing.T) {
	app, sink, _ := newApp(t)
	addWindow(app, "w1", 0)

	if err := app.W.PromptsSvc.Raise(prompts.RaiseArgs{Kind: prompts.KindUpdate, Ref: "1.3.0"}); err != nil {
		t.Fatal(err)
	}
	if err := app.W.PromptsSvc.Raise(prompts.RaiseArgs{Kind: prompts.KindUpdate, Ref: "1.3.0"}); err != nil {
		t.Fatal(err)
	}
	if got := listed(t, app, prompts.KindUpdate, 1); got[0].Target != "w1" || got[0].ID != "update:1.3.0" {
		t.Fatalf("update entry = %+v", got[0])
	}
	if _, ok := sink.Shown("prompt:update"); !ok {
		t.Fatal("no update note")
	}

	if err := app.W.PromptsSvc.Raise(prompts.RaiseArgs{Kind: prompts.KindApproval, Ref: "x"}); code(err) != "E_CONTRACT" {
		t.Fatalf("Raise of a non-update kind = %v, want E_CONTRACT", err)
	}
	if err := app.W.PromptsSvc.Dismiss(prompts.IDArgs{ID: "approval:x"}); code(err) != "E_CONTRACT" {
		t.Fatalf("Dismiss of a non-update id = %v, want E_CONTRACT", err)
	}
	if err := app.W.PromptsSvc.Dismiss(prompts.IDArgs{ID: "update:1.3.0"}); err != nil {
		t.Fatal(err)
	}
	listed(t, app, prompts.KindUpdate, 0)
	if _, ok := sink.Shown("prompt:update"); ok {
		t.Fatal("the update note stayed after Dismiss")
	}
}

func TestNotifyPromptsSetting(t *testing.T) {
	app, sink, _ := newApp(t)
	addWindow(app, "w1", 0)

	if err := app.W.PromptsSvc.SendTest(); err != nil {
		t.Fatal(err)
	}
	if _, ok := sink.Shown("prompt:test"); !ok {
		t.Fatal("SendTest posted nothing")
	}

	off := false
	if _, err := app.W.Settings.Set(bridge.SettingsSetArgs{Patch: model.SettingsPatch{Advanced: &model.AdvancedPatch{NotifyPrompts: &off}}}); err != nil {
		t.Fatal(err)
	}
	before := sink.Sends()
	if err := app.W.PromptsSvc.SendTest(); err != nil {
		t.Fatal(err)
	}
	if err := app.W.PromptsSvc.Raise(prompts.RaiseArgs{Kind: prompts.KindUpdate, Ref: "2.0.0"}); err != nil {
		t.Fatal(err)
	}
	listed(t, app, prompts.KindUpdate, 1)
	if got := sink.Sends(); got != before {
		t.Fatalf("%d notes posted with notifyPrompts off, want 0", got-before)
	}
}

// J-PROMPT-010: each prompt names one live window, queuing only while none exists; dismissed
// prompts stay gone.
func TestPromptsFollowWindows(t *testing.T) {
	app, _, _ := newApp(t)
	live := map[string]bool{}
	open := func(key string, order int) {
		addWindow(app, key, order)
		live[key] = true
	}
	closeWin := func(key string) {
		app.W.Windows.RemoveAndCount(key)
		delete(live, key)
	}
	check := func(step string, want map[string]string) {
		t.Helper()
		all, err := app.W.PromptsSvc.List()
		if err != nil {
			t.Fatal(err)
		}
		got := map[string]string{}
		for _, p := range all {
			if p.Kind != prompts.KindUpdate {
				continue
			}
			got[p.ID] = p.Target
			switch {
			case len(live) == 0 && p.Target != "":
				t.Fatalf("%s: %s targets %q with no window open, want queued", step, p.ID, p.Target)
			case len(live) > 0 && !live[p.Target]:
				t.Fatalf("%s: %s targets %q, not an open window %v", step, p.ID, p.Target, live)
			}
		}
		for id, target := range want {
			if got[id] != target {
				t.Fatalf("%s: %s targets %q, want %q (all %v)", step, id, got[id], target, got)
			}
		}
		if len(got) != len(want) {
			t.Fatalf("%s: prompts %v, want %d of them", step, got, len(want))
		}
	}
	raise := func(ref string) {
		t.Helper()
		if err := app.W.PromptsSvc.Raise(prompts.RaiseArgs{Kind: prompts.KindUpdate, Ref: ref}); err != nil {
			t.Fatal(err)
		}
	}

	open("w1", 0)
	open("w2", 1)
	raise("1.0.0")
	raise("2.0.0")
	listed(t, app, prompts.KindUpdate, 2)
	check("two windows", map[string]string{"update:1.0.0": "w1", "update:2.0.0": "w1"})

	closeWin("w1")
	check("main closed", map[string]string{"update:1.0.0": "w2", "update:2.0.0": "w2"})

	open("w3", 2)
	if err := app.W.PromptsSvc.Claim(prompts.ClaimArgs{ID: "update:2.0.0", WindowKey: "w3"}); err != nil {
		t.Fatal(err)
	}
	check("one claimed", map[string]string{"update:1.0.0": "w2", "update:2.0.0": "w3"})

	closeWin("w3")
	check("claimant closed", map[string]string{"update:1.0.0": "w2", "update:2.0.0": "w2"})

	if err := app.W.PromptsSvc.Dismiss(prompts.IDArgs{ID: "update:1.0.0"}); err != nil {
		t.Fatal(err)
	}
	closeWin("w2")
	check("no window", map[string]string{"update:2.0.0": ""})

	open("w4", 3)
	check("window back", map[string]string{"update:2.0.0": "w4"})
	open("w5", 4)
	closeWin("w4")
	check("churn", map[string]string{"update:2.0.0": "w5"})
}

// A click on a prompt's note shows that kind's popup in the window it is routed to.
func TestPromptNoteClickReveals(t *testing.T) {
	app, sink, clock := newApp(t)
	addWindow(app, "w", 0)
	confirmScript(t, app, "first")
	advance(t, clock, 30*time.Second)
	entry := listed(t, app, prompts.KindSchedule, 1)[0]
	var data map[string]string
	testx.WaitUntil(t, wait, func() bool {
		note, ok := sink.Shown("prompt:schedule")
		data = note.Data
		return ok
	})

	mark := app.Events.Mark()
	clicked := make(map[string]any, len(data))
	for k, v := range data {
		clicked[k] = v
	}
	app.W.NotificationClick(clicked)
	evs := app.Events.Since(mark, bridge.ChannelPromptsReveal)
	if len(evs) != 1 || evs[0].Window != "w" {
		t.Fatalf("reveal events = %+v, want one addressed to w", evs)
	}
	var payload bridge.PromptRevealEvent
	evs[0].Decode(t, &payload)
	if payload.ID != entry.ID {
		t.Fatalf("revealed %q, want %q", payload.ID, entry.ID)
	}
}
