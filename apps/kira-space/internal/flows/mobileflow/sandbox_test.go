package mobileflow_test

import (
	"net/http"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp/testopts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
	"github.com/kirathecat/kira-studio/internal/testx"
)

const sandboxScenario = "mobile-sandbox"

// The phone shows the owner's sandbox, its coverage and a standing denial, and may acknowledge the
// denial with the write flag alone; it never edits the sandbox. Contract mobile-sandbox:
// tests/mobile/sandbox.spec.ts renders the same board and posts the same args.
func TestPhoneSandboxDenial(t *testing.T) {
	f := newFixture(t, wireapp.WithSandbox(testopts.Sandbox{Mode: testopts.SandboxFake, Enforced: true}))
	app := f.app
	sd := adewire.LaunchSandbox{
		Access: adewire.SandboxWrite, Network: adewire.SandboxNetworkAllowlist, Hosts: []string{"example.com"},
	}
	if _, err := app.W.AdeTask.UpdateTask(ctx, adewire.UpdateTaskArgs{TaskID: f.task.ID, Patch: adewire.TaskPatch{Sandbox: &sd}}); err != nil {
		t.Fatalf("UpdateTask sandbox: %v", err)
	}
	f.startSession(t)
	var run string
	testx.WaitUntil(t, waitFor, func() bool {
		res, err := app.Test.Sandbox(ctx)
		if err != nil {
			t.Fatalf("Sandbox: %v", err)
		}
		run = res.WatchedRun
		return run != ""
	})
	injected, err := app.Test.InjectDenial(ctx, testseam.InjectDenialArgs{RunID: run, Op: "network", Target: "evil.test:443"})
	if err != nil {
		t.Fatalf("InjectDenial: %v", err)
	}
	if !injected.Watched {
		t.Fatal("denial not injected")
	}
	testx.WaitUntil(t, waitFor, func() bool { return f.taskNow(t).SandboxDenial != nil })

	p, deviceID := pairedPhone(t, f)
	setWrite := func(on bool) {
		t.Helper()
		if err := app.W.Mobile.SetDevicePermissions(bridge.MobileDevicePermissionsArgs{ID: deviceID, Write: on}); err != nil {
			t.Fatal(err)
		}
	}
	r := p.get("/api/ade/board")
	if r.Status != http.StatusOK {
		t.Fatalf("GET board = %d %s", r.Status, r.Body)
	}
	var got adewire.Board
	r.json(t, &got)
	var seen adewire.Task
	for _, tk := range got.Tasks {
		if tk.ID == f.task.ID {
			seen = tk
		}
	}
	if seen.Sandbox.Access != adewire.SandboxWrite || len(seen.Sandbox.Hosts) != 1 || seen.SandboxDenial == nil || seen.SandboxDenial.Target != "evil.test:443" {
		t.Fatalf("phone task = %+v, want the sandbox and its denial", seen)
	}
	app.Contract(t, sandboxScenario, "http:GET /api/ade/board#denied", r.raw(t), taskMasks)

	args := map[string]string{"taskId": f.task.ID}
	setWrite(false)
	if r := p.post("/api/ade/tasks/sandbox/ack", args); r.Status != http.StatusForbidden || r.code(t) != "E_WRITE_OFF" {
		t.Fatalf("ack without write = %d %s", r.Status, r.Body)
	}
	if f.taskNow(t).SandboxDenial == nil {
		t.Fatal("a refused ack cleared the denial")
	}
	setWrite(true)
	if r := p.post("/api/ade/tasks/sandbox/ack", map[string]string{}); r.Status != http.StatusBadRequest {
		t.Fatalf("ack without a task = %d %s, want 400", r.Status, r.Body)
	}
	ack := p.send(http.MethodPost, "/api/ade/tasks/sandbox/ack", args, "0198a3b4-0000-7000-8000-000000000021")
	if ack.Status != http.StatusOK {
		t.Fatalf("ack = %d %s", ack.Status, ack.Body)
	}
	app.Contract(t, sandboxScenario, "args:POST /api/ade/tasks/sandbox/ack", args)

	after := f.taskNow(t)
	if after.SandboxDenial != nil || after.Sandbox.Access != adewire.SandboxWrite {
		t.Fatalf("task after ack = %+v, want no denial and the same sandbox", after)
	}
	var acked bool
	tl, err := app.W.AdeTask.Timeline(ctx, adewire.TaskArgs{TaskID: f.task.ID})
	if err != nil {
		t.Fatal(err)
	}
	for _, e := range tl.Events {
		if e.Kind == adewire.EventSandboxAck && e.Actor.Role == "user" {
			acked = true
		}
	}
	if !acked {
		t.Fatalf("timeline has no sandbox.ack by the user: %+v", tl.Events)
	}
	f.release(t)
}
