package dbmcpflow

import (
	"slices"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/hostcall"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// An approval raises the window once per burst, for both stages, until dbMcp.focusOnApproval is
// off; contract dbmcp-focus: tests/ui/dbmcp-focus.spec.ts.
func TestDbMcpApprovalFocus(t *testing.T) {
	f := newFixture(t, wireapp.WithClock(time.Date(2030, 1, 7, 9, 0, 0, 0, time.UTC)), wireapp.WithWindowFocus())
	clock := f.app.Clock(testseam.ClockScheduler)
	window := f.window()
	sess, err := f.connect(t, f.token(t))
	if err != nil {
		t.Fatal(err)
	}
	defer sess.Close()

	const write = "insert into notes (body) values ('three')"
	// away is the user in another app, long after the last raise.
	away := func() {
		f.app.Focus.Blur()
		clock.Advance(3 * time.Second)
	}
	raised := func(n int) {
		t.Helper()
		testx.WaitUntil(t, 10*time.Second, func() bool { return len(f.app.Focus.Keys()) == n })
	}

	away()
	first := callAsync(sess, f.connID, write)
	req := f.pending(t)
	raised(1)
	if keys := f.app.Focus.Keys(); !slices.Equal(keys, []string{window}) {
		t.Fatalf("raised %v, want [w1]", keys)
	}
	entry := f.dbmcpEntries(t, 1)[0]
	f.app.Events.Wait(t, bridge.ChannelPromptsReveal, func(e wireapp.Event) bool {
		var p struct{ ID string }
		e.Decode(t, &p)
		return e.Window == window && p.ID == entry.ID
	}, 10*time.Second)

	// Inside the quiet window a second request queues without another raise.
	f.app.Focus.Blur()
	second := callAsync(sess, f.connID, write)
	f.dbmcpEntries(t, 2)

	// Answering raises nothing, queue advance included.
	f.answer(t, false, req.RequestID)
	wait(t, first)
	f.answer(t, false, f.pending(t).RequestID)
	wait(t, second)
	f.dbmcpEntries(t, 0)

	// Preview on: the query stage and the response stage each raise.
	f.setPreview(t, true)
	away()
	third := callAsync(sess, f.connID, write)
	raised(2)
	away()
	f.answer(t, true, f.pending(t).RequestID)
	testx.WaitUntil(t, 10*time.Second, func() bool { return f.stageNow(t) == "response" })
	raised(3)
	f.answer(t, true, f.pending(t).RequestID)
	wait(t, third)

	// Off: the window stays put and the notification still shows.
	off := false
	args := bridge.SettingsSetArgs{Patch: model.SettingsPatch{DbMcp: &model.DbMcpPatch{FocusOnApproval: &off}}}
	if _, err := f.app.W.Settings.Set(args); err != nil {
		t.Fatal(err)
	}
	f.app.Contract(t, "dbmcp-focus", "args:SettingsService.Set", args)
	away()
	shown := len(f.app.Notifications.Shown())
	fourth := callAsync(sess, f.connID, write)
	f.dbmcpEntries(t, 1)
	testx.WaitUntil(t, 10*time.Second, func() bool {
		return slices.ContainsFunc(f.app.Notifications.Shown()[shown:], func(n hostcall.Notification) bool { return n.ID == "prompt:approval" })
	})
	// Nothing to wait on when a call must not happen; give a stray goroutine time to show itself.
	time.Sleep(300 * time.Millisecond)
	if keys := f.app.Focus.Keys(); len(keys) != 3 {
		t.Fatalf("raised %v with the setting off, want no new raise", keys)
	}
	f.answer(t, false, f.pending(t).RequestID)
	wait(t, fourth)
}

// window is the key of the window the backend opened at its start.
func (f *fixture) window() string { return f.app.WindowMgr.Keys()[0] }

// away takes the focus from the app, as when the user works elsewhere: a focused window gets no
// notification and no raise.
func (f *fixture) away() { f.app.Focus.Blur() }

// notified is the last notification shown under id.
func (f *fixture) notified(id string) (hostcall.Notification, bool) {
	shown := f.app.Notifications.Shown()
	for i := len(shown) - 1; i >= 0; i-- {
		if shown[i].ID == id {
			return shown[i], true
		}
	}
	return hostcall.Notification{}, false
}
