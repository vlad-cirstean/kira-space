package promptflow_test

import (
	"errors"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/hostcall"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/prompts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/scriptruns"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/scripts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
	"github.com/kirathecat/kira-studio/internal/flowtest"
	"github.com/kirathecat/kira-studio/internal/flowtest/notifysink"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/testx"
)

const wait = 20 * time.Second

var start = time.Date(2030, 1, 7, 8, 59, 30, 0, time.UTC)

func newApp(t *testing.T) (*wireapp.App, *notifysink.Sink, *wireapp.Clock) {
	t.Helper()
	sink := notifysink.New()
	app := wireapp.New(t, wireapp.WithClock(start),
		wireapp.WithHost(hostcall.NotifyShow, sink.Show), wireapp.WithHost(hostcall.NotifyClear, sink.Clear))
	// A prompt notifies only while its window is not focused.
	app.Focus.Blur()
	return app, sink, app.Clock(testseam.ClockScheduler)
}

// openWindow opens a further window behind another application.
func openWindow(t *testing.T, app *wireapp.App) string {
	t.Helper()
	key := app.OpenWindow(t)
	app.Focus.Blur()
	return key
}

// advance waits for the scheduler loop to sleep, then moves the clock.
func advance(t *testing.T, clock *wireapp.Clock, d time.Duration) {
	t.Helper()
	if !clock.BlockUntil(1, wait) {
		t.Fatal("the scheduler never armed a timer")
	}
	clock.Advance(d)
}

func code(err error) string {
	var ie *ipcerr.Error
	if errors.As(err, &ie) {
		return ie.Code
	}
	return ""
}

// listed waits until the router lists exactly n prompts of kind and returns them.
func listed(t *testing.T, app *wireapp.App, kind prompts.Kind, n int) []prompts.Routed {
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

func count(t *testing.T, app *wireapp.App, kind prompts.Kind) int {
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

func target(t *testing.T, app *wireapp.App, id string) string {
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

func confirmScript(t *testing.T, app *wireapp.App, name string) scripts.CustomScript {
	t.Helper()
	rec, err := app.W.CustomScripts.Create(scripts.CreateArgs{Fields: scripts.CustomScriptFields{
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
	b := app.FirstWindow()
	a := openWindow(t, app)
	if key, err := app.W.PromptsSvc.MainWindow(); err != nil || key != b {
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
		if e.Target != b {
			t.Fatalf("%s targets %q, want b", e.ID, e.Target)
		}
	}
	app.Contract(t, "prompts-route", "PromptsService.List#two-waiting", entries, flowtest.Mask("createdAt"), flowtest.Replace(b, "b"))
	note, ok := sink.Shown("prompt:schedule")
	if !ok || note.Title != "2 scripts wait for confirmation" {
		t.Fatalf("shown note = %+v, %v; want the count title", note, ok)
	}

	first := entries[0].ID
	app.WindowMgr.Vanish(t, b)
	if got := target(t, app, first); got != a {
		t.Fatalf("after b closed, target = %q, want a", got)
	}
	app.WindowMgr.Vanish(t, a)
	if got := target(t, app, first); got != "" {
		t.Fatalf("with no window, target = %q, want queued", got)
	}
	c := openWindow(t, app)
	if got := target(t, app, first); got != c {
		t.Fatalf("after c opened, target = %q, want c", got)
	}

	d := openWindow(t, app)
	if err := app.W.PromptsSvc.Claim(prompts.ClaimArgs{ID: first, WindowKey: d}); err != nil {
		t.Fatal(err)
	}
	if got := target(t, app, first); got != d {
		t.Fatalf("claimed target = %q, want d", got)
	}
	if err := app.W.PromptsSvc.Claim(prompts.ClaimArgs{ID: "schedule:nope", WindowKey: d}); code(err) != "E_NOT_FOUND" {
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

func runScript(t *testing.T, app *wireapp.App, runID string) string {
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
	w1 := app.FirstWindow()

	if err := app.W.PromptsSvc.Raise(prompts.RaiseArgs{Kind: prompts.KindUpdate, Ref: "1.3.0"}); err != nil {
		t.Fatal(err)
	}
	if err := app.W.PromptsSvc.Raise(prompts.RaiseArgs{Kind: prompts.KindUpdate, Ref: "1.3.0"}); err != nil {
		t.Fatal(err)
	}
	if got := listed(t, app, prompts.KindUpdate, 1); got[0].Target != w1 || got[0].ID != "update:1.3.0" {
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
	open := func() string {
		var key string
		if len(app.WindowMgr.Keys()) == 1 && len(live) == 0 {
			key = app.FirstWindow()
		} else {
			key = openWindow(t, app)
		}
		live[key] = true
		return key
	}
	closeWin := func(key string) {
		app.WindowMgr.Vanish(t, key)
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

	w1 := open()
	w2 := open()
	raise("1.0.0")
	raise("2.0.0")
	listed(t, app, prompts.KindUpdate, 2)
	check("two windows", map[string]string{"update:1.0.0": w1, "update:2.0.0": w1})

	closeWin(w1)
	check("main closed", map[string]string{"update:1.0.0": w2, "update:2.0.0": w2})

	w3 := open()
	if err := app.W.PromptsSvc.Claim(prompts.ClaimArgs{ID: "update:2.0.0", WindowKey: w3}); err != nil {
		t.Fatal(err)
	}
	check("one claimed", map[string]string{"update:1.0.0": w2, "update:2.0.0": w3})

	closeWin(w3)
	check("claimant closed", map[string]string{"update:1.0.0": w2, "update:2.0.0": w2})

	if err := app.W.PromptsSvc.Dismiss(prompts.IDArgs{ID: "update:1.0.0"}); err != nil {
		t.Fatal(err)
	}
	closeWin(w2)
	check("no window", map[string]string{"update:2.0.0": ""})

	w4 := open()
	check("window back", map[string]string{"update:2.0.0": w4})
	w5 := open()
	closeWin(w4)
	check("churn", map[string]string{"update:2.0.0": w5})
}

// A click on a prompt's note shows that kind's popup in the window it is routed to.
func TestPromptNoteClickReveals(t *testing.T) {
	app, sink, clock := newApp(t)
	w := app.FirstWindow()
	confirmScript(t, app, "first")
	advance(t, clock, 30*time.Second)
	entry := listed(t, app, prompts.KindSchedule, 1)[0]
	var noteID string
	testx.WaitUntil(t, wait, func() bool {
		note, ok := sink.Shown("prompt:schedule")
		noteID = note.ID
		return ok
	})

	mark := app.Events.Mark()
	app.Os(t, hostcall.OsEvent{Event: hostcall.OsNotificationClick, ID: noteID})
	evs := app.Events.Since(mark, bridge.ChannelPromptsReveal)
	if len(evs) != 1 || evs[0].Window != w {
		t.Fatalf("reveal events = %+v, want one addressed to w", evs)
	}
	var payload bridge.PromptRevealEvent
	evs[0].Decode(t, &payload)
	if payload.ID != entry.ID {
		t.Fatalf("revealed %q, want %q", payload.ID, entry.ID)
	}
}
