package adeflow_test

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/hosts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/prompts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
)

// A host is added, built, started, edited, stopped and removed through HostsService, and each
// state change reaches every window. UI half: tests/ui hosts.spec.ts (scenario hosts).
func TestHostsService(t *testing.T) {
	app := wireapp.New(t, wireapp.WithHosts(), wireapp.WithTrackerGrace(time.Second))
	svc := app.W.HostsSvc

	if list, err := svc.List(); err != nil || len(list) != 0 {
		t.Fatalf("List before any host = %+v, %v, want none", list, err)
	}
	seed := 50
	added, err := svc.Add(bridge.HostFieldsArgs{Name: "build box", Image: hosts.ImageSpec{Kind: hosts.ImageKiraDev}, SeedDepth: &seed})
	if err != nil {
		t.Fatal(err)
	}
	if added.State != "absent" || added.Kind != hosts.KindDocker || added.SeedDepth == nil || *added.SeedDepth != 50 {
		t.Fatalf("added host = %+v, want an absent Docker host with seed depth 50", added)
	}
	list, _ := svc.List()
	app.Contract(t, "hosts", "HostsService.List#absent", list)
	if list[0].Remote {
		t.Fatalf("host over a local daemon = %+v, want remote false", list[0])
	}

	// A tcp or ssh endpoint makes every host remote; Local never lists.
	app.Setenv("DOCKER_HOST", "tcp://127.0.0.1:1")
	app.Restart()
	svc = app.W.HostsSvc
	remote, _ := svc.List()
	if len(remote) != 1 || !remote[0].Remote {
		t.Fatalf("host over a remote daemon = %+v, want remote true", remote)
	}
	app.Contract(t, "hosts", "HostsService.List#remote", remote)
	app.Setenv("DOCKER_HOST", "")
	app.Restart()
	svc = app.W.HostsSvc

	if _, err := svc.Add(bridge.HostFieldsArgs{Name: "build box", Image: hosts.ImageSpec{Kind: hosts.ImageKiraDev}}); err == nil ||
		!strings.Contains(err.Error(), "A host with this name already exists.") {
		t.Fatalf("Add with a taken name = %v, want the name-taken text", err)
	}
	if _, err := svc.Add(bridge.HostFieldsArgs{Name: "custom", Image: hosts.ImageSpec{Kind: hosts.ImageCustom}}); err == nil ||
		!strings.Contains(err.Error(), "A custom image needs a base image.") {
		t.Fatalf("Add of a custom image without a base = %v, want the base text", err)
	}

	mark := app.Events.Mark()
	started, err := svc.Start(ctx, bridge.HostIDArgs{ID: added.ID})
	if err != nil {
		t.Fatal(err)
	}
	if started.State != "connected" || started.RunnerVersion == "" {
		t.Fatalf("started host = %+v, want connected with the runner version", started)
	}
	ev := app.Events.WaitAfter(t, mark, bridge.ChannelHostsChanged, func(e wireapp.Event) bool {
		var got []bridge.HostView
		e.Decode(t, &got)
		return len(got) == 1 && got[0].State == "connected"
	}, waitFor)
	list, _ = svc.List()
	app.Contract(t, "hosts", "HostsService.List#connected", list)
	_ = ev

	if log, err := svc.BuildLog(bridge.HostIDArgs{ID: added.ID}); err != nil || !strings.Contains(log, "built stand-in image") {
		t.Fatalf("BuildLog = %q, %v, want the image build output", log, err)
	}

	renamed, err := svc.Update(bridge.UpdateHostArgs{ID: added.ID, HostFieldsArgs: bridge.HostFieldsArgs{Name: "ci box", Image: added.Image}})
	if err != nil || renamed.Name != "ci box" || renamed.SeedDepth != nil {
		t.Fatalf("Update = %+v, %v, want the new name and full history", renamed, err)
	}

	// Stop all of the host asks first, with the host as the prompt ref.
	if err := app.W.WorkSvc.AskStopAll(bridge.WorkHostArgs{Host: added.ID}); err != nil {
		t.Fatal(err)
	}
	if ps := promptOf(app, prompts.KindStopWork); len(ps) != 1 || ps[0].ID != "stop-work:"+added.ID {
		t.Fatalf("stop-work prompts = %+v, want one for the host", ps)
	}
	if err := app.W.WorkSvc.DismissStopAll(bridge.WorkHostArgs{Host: added.ID}); err != nil {
		t.Fatal(err)
	}

	stopped, err := svc.Stop(ctx, bridge.HostIDArgs{ID: added.ID})
	if err != nil || stopped.State != "stopped" || stopped.RunnerVersion != "" {
		t.Fatalf("Stop = %+v, %v, want a stopped host", stopped, err)
	}
	list, _ = svc.List()
	app.Contract(t, "hosts", "HostsService.List#stopped", list)

	// The desktop's mirrors and task caches of the host go with it.
	kept := filepath.Join(app.SpaceHome, "hosts", added.ID, "mirrors", "repo.git")
	if err := os.MkdirAll(kept, 0o755); err != nil {
		t.Fatal(err)
	}
	mark = app.Events.Mark()
	if err := svc.Remove(ctx, bridge.HostIDArgs{ID: added.ID}); err != nil {
		t.Fatal(err)
	}
	if _, err := os.Stat(filepath.Join(app.SpaceHome, "hosts", added.ID)); !os.IsNotExist(err) {
		t.Fatalf("host folder after Remove: %v, want it gone", err)
	}
	app.Events.WaitAfter(t, mark, bridge.ChannelHostsChanged, func(e wireapp.Event) bool {
		var got []bridge.HostView
		e.Decode(t, &got)
		return len(got) == 0
	}, waitFor)
}

// Build makes the image without starting the container; Recreate replaces a running container and
// reconnects the runner.
func TestHostsBuildRecreate(t *testing.T) {
	app := wireapp.New(t, wireapp.WithHosts(), wireapp.WithTrackerGrace(time.Second))
	svc := app.W.HostsSvc
	added, err := svc.Add(bridge.HostFieldsArgs{Name: "rebuild box", Image: hosts.ImageSpec{Kind: hosts.ImageKiraDev}})
	if err != nil {
		t.Fatal(err)
	}
	built, err := svc.Build(ctx, bridge.HostIDArgs{ID: added.ID})
	if err != nil || built.State != "absent" || built.RecreatePending {
		t.Fatalf("Build = %+v, %v, want an absent host with nothing to recreate", built, err)
	}
	if log, err := svc.BuildLog(bridge.HostIDArgs{ID: added.ID}); err != nil || !strings.Contains(log, "built stand-in image") {
		t.Fatalf("BuildLog = %q, %v, want the image build output", log, err)
	}
	if _, err := svc.Start(ctx, bridge.HostIDArgs{ID: added.ID}); err != nil {
		t.Fatal(err)
	}
	if rebuilt, err := svc.Build(ctx, bridge.HostIDArgs{ID: added.ID}); err != nil || rebuilt.State != "connected" || rebuilt.RecreatePending {
		t.Fatalf("Build of a running host = %+v, %v, want it still connected on the same image", rebuilt, err)
	}
	recreated, err := svc.Recreate(ctx, bridge.HostIDArgs{ID: added.ID})
	if err != nil || recreated.State != "connected" || recreated.RunnerVersion == "" {
		t.Fatalf("Recreate = %+v, %v, want a connected host with the runner version", recreated, err)
	}
	if err := svc.Remove(ctx, bridge.HostIDArgs{ID: added.ID}); err != nil {
		t.Fatal(err)
	}
}

// A host with a task refuses Remove and keeps its container.
func TestHostsRemoveRefusals(t *testing.T) {
	f := newHostFixture(t, nil, "")
	svc := f.app.W.HostsSvc
	if err := svc.Remove(ctx, bridge.HostIDArgs{ID: f.hostID}); err == nil || !strings.Contains(err.Error(), "Tasks still use it") {
		t.Fatalf("Remove of a host with a task = %v, want the in-use text", err)
	}
	if list, _ := svc.List(); len(list) != 1 {
		t.Fatalf("hosts after the refusal = %+v, want the host kept", list)
	}
}

// A host whose start failed after the container came up sits in error with the container running;
// Stop works from there and leaves it stopped. UI half: tests/ui hosts.spec.ts (scenario hosts).
func TestHostsStopFromError(t *testing.T) {
	app := wireapp.New(t, wireapp.WithHosts(), wireapp.WithTrackerGrace(time.Second))
	svc := app.W.HostsSvc
	added, err := svc.Add(bridge.HostFieldsArgs{Name: "broken box", Image: hosts.ImageSpec{Kind: hosts.ImageKiraDev}})
	if err != nil {
		t.Fatal(err)
	}
	if err := app.Test.HostStart(ctx, testseam.HostStartArgs{Fail: "The image has no git."}); err != nil {
		t.Fatal(err)
	}
	if _, err := svc.Start(ctx, bridge.HostIDArgs{ID: added.ID}); err == nil {
		t.Fatal("Start of a host that fails its check succeeded")
	}
	list, _ := svc.List()
	if len(list) != 1 || list[0].State != "error" || !hostRunning(t, app) {
		t.Fatalf("host after the failed start = %+v, container running %v, want error with it running", list, hostRunning(t, app))
	}
	app.Contract(t, "hosts", "HostsService.List#error", list)

	stopped, err := svc.Stop(ctx, bridge.HostIDArgs{ID: added.ID})
	if err != nil || stopped.State != "stopped" || hostRunning(t, app) {
		t.Fatalf("Stop from error = %+v, %v, container running %v, want stopped", stopped, err, hostRunning(t, app))
	}
}

// hostRunning reports whether the stand-in host's container runs.
func hostRunning(t *testing.T, app *wireapp.App) bool {
	t.Helper()
	res, err := app.Test.HostState(ctx)
	if err != nil {
		t.Fatalf("HostState: %v", err)
	}
	return res.Running
}
