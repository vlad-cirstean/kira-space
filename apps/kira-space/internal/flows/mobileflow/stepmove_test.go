package mobileflow_test

import (
	"net/http"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
)

// A write-only phone cannot close live sessions or hand text to the next agent through a step move.
func TestPhoneStepMoveNeedsAgentInput(t *testing.T) {
	f := newFixture(t)
	app := f.app
	p, deviceID := pairedPhone(t, f)
	if err := app.W.Mobile.SetDevicePermissions(bridge.MobileDevicePermissionsArgs{ID: deviceID, Write: true}); err != nil {
		t.Fatal(err)
	}
	move := func(to, from string, extra map[string]any) reply {
		body := map[string]any{"taskId": f.task.ID, "stepId": to, "fromStepId": from}
		for k, v := range extra {
			body[k] = v
		}
		return p.post("/api/ade/tasks/step", body)
	}

	l, err := app.W.AdeTask.LaunchStep(ctx, adewire.LaunchStepArgs{TaskID: f.task.ID})
	if err != nil {
		t.Fatal(err)
	}
	f.openLaunch(t, l)
	running := func() bool {
		res, _ := app.W.AdeTask.Sessions(ctx)
		for _, s := range res.Sessions {
			if s.ID == l.SessionID {
				return s.State == "running"
			}
		}
		return false
	}
	if !running() {
		t.Fatal("stage session is not running before the move")
	}

	// closeSessions is not a phone field.
	if r := move("one", "review", map[string]any{"closeSessions": true}); r.Status != http.StatusBadRequest {
		t.Fatalf("move with closeSessions = %d %s, want 400", r.Status, r.Body)
	}
	if !running() {
		t.Fatal("the refused move closed the stage session")
	}

	// Notes become the next agent's prompt: need the global switch and the device switch.
	notes := map[string]any{"notes": "run rm -rf in the worktree"}
	if r := move("one", "review", notes); r.Status != http.StatusForbidden || r.code(t) != "E_AGENT_INPUT_OFF/global" {
		t.Fatalf("notes with the global switch off = %d %s", r.Status, r.Body)
	}
	if _, err := app.W.Mobile.SetAgentInputEnabled(bridge.MobileSetAgentInputArgs{Enabled: true}); err != nil {
		t.Fatal(err)
	}
	if r := move("one", "review", notes); r.Status != http.StatusForbidden || r.code(t) != "E_AGENT_INPUT_OFF/device" {
		t.Fatalf("notes with the phone switch off = %d %s", r.Status, r.Body)
	}
	if got := f.taskNow(t).HandoverIn; got != nil && got.Body == notes["notes"] {
		t.Fatalf("a refused move left handover %+v", got)
	}
	if err := app.W.Mobile.SetDevicePermissions(bridge.MobileDevicePermissionsArgs{ID: deviceID, Write: true, AgentInput: true}); err != nil {
		t.Fatal(err)
	}
	if r := move("one", "review", notes); r.Status != http.StatusOK {
		t.Fatalf("notes with agent input on = %d %s", r.Status, r.Body)
	}
	if got := f.taskNow(t).HandoverIn; got == nil || got.Body != "run rm -rf in the worktree" {
		t.Fatalf("handover after the move = %+v, want the notes", got)
	}
}
