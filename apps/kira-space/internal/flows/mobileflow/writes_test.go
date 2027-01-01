package mobileflow_test

import (
	"bytes"
	"encoding/json"
	"net/http"
	"slices"
	"testing"

	"github.com/google/uuid"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/internal/flowtest"
	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// shelfTitles lists the titles of the named tasks on one shelf, in shelf order.
func shelfTitles(t *testing.T, app *wireapp.App, shelf string, names ...string) []string {
	t.Helper()
	b, err := app.W.AdeTask.Board(ctx)
	if err != nil {
		t.Fatal(err)
	}
	title := map[string]adewire.Task{}
	for _, tk := range b.Tasks {
		title[tk.ID] = tk
	}
	var out []string
	for _, id := range b.Plan.Order {
		tk := title[id]
		_, dated := b.Plan.Day[id]
		onBacklog := slices.Contains(b.Plan.Backlog, id)
		if dated || tk.Kind == "review" || onBacklog != (shelf == adewire.ShelfBacklog) || !slices.Contains(names, tk.Title) {
			continue
		}
		out = append(out, tk.Title)
	}
	return out
}

func TestPhoneWrites(t *testing.T) {
	f := newFixture(t)
	app := f.app
	p, deviceID := pairedPhone(t, f)
	setPerms := func(write bool) {
		t.Helper()
		if err := app.W.Mobile.SetDevicePermissions(bridge.MobileDevicePermissionsArgs{ID: deviceID, Write: write}); err != nil {
			t.Fatal(err)
		}
	}

	setPerms(false)
	r := p.post("/api/ade/later/items", map[string]string{"title": "refused"})
	if r.Status != http.StatusForbidden || r.code(t) != "E_WRITE_OFF" {
		t.Fatalf("write without permission = %d %s", r.Status, r.Body)
	}
	if got := shelfTitles(t, app, adewire.ShelfLater, "refused"); len(got) != 0 {
		t.Fatalf("a refused write changed Later: %v", got)
	}

	setPerms(true)
	if r := p.send(http.MethodPost, "/api/ade/later/items", map[string]string{"title": "x"}, ""); r.Status != http.StatusBadRequest || r.code(t) != "E_IDEMPOTENCY_KEY" {
		t.Fatalf("write without an Idempotency-Key = %d %s", r.Status, r.Body)
	}
	key := ids.NewID() // v7; p.post below sends v4 keys, which still run once
	first := p.send(http.MethodPost, "/api/ade/later/items", map[string]string{"title": "first"}, key)
	if first.Status != http.StatusOK {
		t.Fatalf("later add = %d %s", first.Status, first.Body)
	}
	app.Contract(t, "mobile-board", "args:POST /api/ade/later/items", map[string]string{"title": "first"})
	app.Contract(t, "mobile-board", "http:POST /api/ade/later/items", first.raw(t), flowtest.Mask("createdAt"))
	replay := p.send(http.MethodPost, "/api/ade/later/items", map[string]string{"title": "first"}, key)
	if replay.Status != http.StatusOK || replay.Header.Get("Idempotent-Replay") != "true" || !bytes.Equal(replay.Body, first.Body) {
		t.Fatalf("replay = %d %q (replay header %q), want the first response again", replay.Status, replay.Body, replay.Header.Get("Idempotent-Replay"))
	}
	names := []string{"first", "second"}
	if got := shelfTitles(t, app, adewire.ShelfLater, names...); !slices.Equal(got, []string{"first"}) {
		t.Fatalf("Later after a replayed add = %v, want one task", got)
	}
	var second adewire.Task
	r = p.post("/api/ade/later/items", map[string]string{"title": "second"})
	r.json(t, &second)
	if got := shelfTitles(t, app, adewire.ShelfLater, names...); !slices.Equal(got, []string{"second", "first"}) {
		t.Fatalf("Later = %v, want the newest first", got)
	}
	move := map[string]string{"taskId": second.ID, "shelf": adewire.ShelfBacklog, "beforeId": ""}
	if r := p.post("/api/ade/shelf/move", move); r.Status != http.StatusOK {
		t.Fatalf("shelf move = %d %s", r.Status, r.Body)
	}
	app.Contract(t, "mobile-board", "args:POST /api/ade/shelf/move", move)
	if got := shelfTitles(t, app, adewire.ShelfLater, names...); !slices.Equal(got, []string{"first"}) {
		t.Fatalf("Later after the move = %v, want first", got)
	}
	if got := shelfTitles(t, app, adewire.ShelfBacklog, names...); !slices.Equal(got, []string{"second"}) {
		t.Fatalf("Backlog after the move = %v, want second", got)
	}

	// A take over asks the desktop window to open the terminal, then waits.
	live := adewire.Session{ID: f.sessionID}
	if _, err := app.W.Mobile.SetAgentInputEnabled(bridge.MobileSetAgentInputArgs{Enabled: true}); err != nil {
		t.Fatal(err)
	}
	if err := app.W.Mobile.SetDevicePermissions(bridge.MobileDevicePermissionsArgs{ID: deviceID, Write: true, AgentInput: true}); err != nil {
		t.Fatal(err)
	}
	mark := app.Events.Mark()
	launched := make(chan bridge.WindowOpenLaunchEvent, 1)
	go func() {
		ev := app.Events.WaitAfter(t, mark, bridge.ChannelMobileOpenLaunch, nil, waitFor)
		var open bridge.WindowOpenLaunchEvent
		ev.Decode(t, &open)
		if ev.Window != desktopWindow {
			t.Errorf("open-launch sent to %q, want %s", ev.Window, desktopWindow)
		}
		f.openLaunch(t, open.Launch)
		if err := app.W.Mobile.LaunchOpened(bridge.MobileLaunchOpenedArgs{TerminalID: open.Launch.TerminalID}); err != nil {
			t.Errorf("LaunchOpened: %v", err)
		}
		launched <- open
	}()
	r = p.post("/api/agent/sessions/"+live.ID+"/take-over", map[string]string{})
	if r.Status != http.StatusOK {
		t.Fatalf("take over = %d %s", r.Status, r.Body)
	}
	open := <-launched
	var res struct {
		SessionID string `json:"sessionId"`
	}
	r.json(t, &res)
	if res.SessionID == "" || res.SessionID != open.Launch.SessionID || open.TaskID != f.task.ID {
		t.Fatalf("take over result %+v for event %+v", res, open)
	}
	testx.WaitUntil(t, waitFor, func() bool {
		sessions, _ := app.W.AdeTask.Sessions(ctx)
		for _, s := range sessions.Sessions {
			if s.ID == res.SessionID {
				return s.State == "running" && s.TerminalID == open.Launch.TerminalID
			}
		}
		return false
	})
	f.release(t)
}

// v7 and v4 keys each run once and replay; a short non-UUID key is refused.
func TestPhoneIdempotencyKeys(t *testing.T) {
	f := newFixture(t)
	p, deviceID := pairedPhone(t, f)
	if err := f.app.W.Mobile.SetDevicePermissions(bridge.MobileDevicePermissionsArgs{ID: deviceID, Write: true}); err != nil {
		t.Fatal(err)
	}
	const path = "/api/ade/later/items"
	if r := p.send(http.MethodPost, path, map[string]string{"title": "bad"}, "abc"); r.Status != http.StatusBadRequest || r.code(t) != "E_IDEMPOTENCY_KEY" {
		t.Fatalf("key abc = %d %s", r.Status, r.Body)
	}
	for name, key := range map[string]string{"v7": ids.NewID(), "v4": uuid.NewString()} {
		body := map[string]string{"title": name + " key"}
		first := p.send(http.MethodPost, path, body, key)
		again := p.send(http.MethodPost, path, body, key)
		if first.Status != http.StatusOK || again.Header.Get("Idempotent-Replay") != "true" || !bytes.Equal(first.Body, again.Body) {
			t.Fatalf("%s key: first %d, replay %d (replay header %q)", name, first.Status, again.Status, again.Header.Get("Idempotent-Replay"))
		}
		if got := shelfTitles(t, f.app, adewire.ShelfLater, body["title"]); len(got) != 1 {
			t.Fatalf("%s key ran %d times, want once", name, len(got))
		}
	}
}

// Write rows need the device's write flag; agent rows need the global switch first, then the device
// flag.
func TestPhonePermissionMatrix(t *testing.T) {
	f := newFixture(t)
	app := f.app
	launch := f.startSession(t)
	p, deviceID := pairedPhone(t, f)
	setPerms := func(write, agentInput bool) {
		t.Helper()
		if err := app.W.Mobile.SetDevicePermissions(bridge.MobileDevicePermissionsArgs{ID: deviceID, Write: write, AgentInput: agentInput}); err != nil {
			t.Fatal(err)
		}
	}
	setGlobal := func(on bool) {
		t.Helper()
		if _, err := app.W.Mobile.SetAgentInputEnabled(bridge.MobileSetAgentInputArgs{Enabled: on}); err != nil {
			t.Fatal(err)
		}
	}
	state := func() string {
		t.Helper()
		board, err := app.W.AdeTask.Board(ctx)
		if err != nil {
			t.Fatal(err)
		}
		sessions, err := app.W.AdeTask.Sessions(ctx)
		if err != nil {
			t.Fatal(err)
		}
		raw, err := json.Marshal(map[string]any{"board": board, "sessions": sessions})
		if err != nil {
			t.Fatal(err)
		}
		return string(raw)
	}
	writes := []struct {
		path string
		body any
	}{
		{"/api/ade/later/items", map[string]string{"title": "denied"}},
		{"/api/ade/shelf/move", map[string]string{"taskId": f.task.ID, "shelf": adewire.ShelfBacklog, "beforeId": ""}},
		{"/api/ade/tasks/done", map[string]any{"taskId": f.task.ID, "done": true}},
		{"/api/ade/tasks/sandbox/ack", map[string]string{"taskId": f.task.ID}},
		{"/api/ade/worktrees/attach", map[string]string{"taskId": f.task.ID, "codeRepoId": "r", "path": "/p"}},
		{"/api/ade/review-comments/state", map[string]string{"branchId": f.branch.ID, "id": "c", "state": "addressed"}},
		{"/api/ade/review-comments/reply", map[string]string{"branchId": f.branch.ID, "id": "c", "text": "no"}},
	}
	agent := []struct {
		path string
		body any
	}{
		{"/api/agent/sessions/" + launch.SessionID + "/send", map[string]string{"message": "hi"}},
		{"/api/agent/sessions/" + launch.SessionID + "/take-over", map[string]string{}},
		{"/api/ade/tasks/start", map[string]string{"taskId": f.task.ID}},
		{"/api/approvals/answer", map[string]any{"ids": []string{"task.create:none"}, "approve": true}},
		{"/api/ade/review-comments/send", map[string]string{"branchId": f.branch.ID}},
	}

	// Write flag off: every write row is refused, whatever the agent flags say.
	for _, agentFlags := range []bool{false, true} {
		setPerms(false, agentFlags)
		setGlobal(agentFlags)
		before := state()
		for _, w := range writes {
			r := p.post(w.path, w.body)
			if r.Status != http.StatusForbidden || r.code(t) != "E_WRITE_OFF" {
				t.Fatalf("%s without write (agent flags %v) = %d %s", w.path, agentFlags, r.Status, r.Body)
			}
		}
		if after := state(); after != before {
			t.Fatalf("refused writes changed the app (agent flags %v)", agentFlags)
		}
	}

	// Agent rows: the global switch, then the device flag; write permission does not help.
	cases := []struct {
		global, device bool
		reason         string
	}{{false, false, "global"}, {false, true, "global"}, {true, false, "device"}}
	setPerms(true, false)
	for _, c := range cases {
		setPerms(true, c.device)
		setGlobal(c.global)
		before := state()
		for _, a := range agent {
			r := p.post(a.path, a.body)
			if r.Status != http.StatusForbidden || r.code(t) != "E_AGENT_INPUT_OFF/"+c.reason {
				t.Fatalf("%s with global %v device %v = %d %s, want E_AGENT_INPUT_OFF/%s", a.path, c.global, c.device, r.Status, r.Body, c.reason)
			}
		}
		terminal := p.get("/api/agent/sessions/" + launch.SessionID + "/terminal")
		if terminal.Status != http.StatusForbidden {
			t.Fatalf("terminal attach with global %v device %v = %d", c.global, c.device, terminal.Status)
		}
		if after := state(); after != before {
			t.Fatalf("refused agent writes changed the app (global %v device %v)", c.global, c.device)
		}
	}

	// With the write flag on, a write row lands once however often replayed.
	setPerms(true, false)
	key := ids.NewID()
	for range 3 {
		if r := p.send(http.MethodPost, "/api/ade/later/items", map[string]string{"title": "allowed"}, key); r.Status != http.StatusOK {
			t.Fatalf("allowed write = %d %s", r.Status, r.Body)
		}
	}
	if got := shelfTitles(t, app, adewire.ShelfLater, "allowed"); len(got) != 1 {
		t.Fatalf("allowed write landed %d times, want once", len(got))
	}
	f.release(t)
}
