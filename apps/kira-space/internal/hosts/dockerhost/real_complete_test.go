package dockerhost_test

import (
	"errors"
	"strings"
	"testing"
	"time"

	flowrig "github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/hosts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/hosts/dockerhost"
	"github.com/kirathecat/kira-studio/internal/flowtest"
	"github.com/kirathecat/kira-studio/internal/runner/runnertest"
)

// A second build of the same record reuses every layer.
func TestCompleteImageCache(t *testing.T) {
	flowtest.Complete(t)
	d := flowrig.RequireDocker(t)
	first := buildImage(t, d, debianGit())
	second := buildImage(t, d, debianGit())
	for _, l := range second.Layers {
		if l.Built {
			t.Errorf("layer %s rebuilt", l.Ref)
		}
	}
	if first.Ref != second.Ref {
		t.Errorf("refs differ: %s vs %s", first.Ref, second.Ref)
	}
}

// Recreate drops the container and keeps both volumes: the agent's login (home) and the work.
func TestCompleteRecreateKeepsVolumes(t *testing.T) {
	flowtest.Complete(t)
	r := newRig(t, debianGit(), "t1")
	buildImage(t, r.d, r.h.Image)
	if _, err := r.m.Start(ctx(t), r.h.ID); err != nil {
		t.Fatal(err)
	}
	r.sh("echo login > /home/kira/.token && echo wip > /kira/work/file")
	r.sh("touch /tmp/gone") // container layer, not a volume
	info, err := r.m.Recreate(ctx(t), r.h.ID)
	if err != nil || info.State != hosts.StateConnected {
		t.Fatalf("Recreate = %+v, %v", info, err)
	}
	if got := r.sh("cat /home/kira/.token /kira/work/file"); got != "login\nwip" {
		t.Errorf("volumes = %q", got)
	}
	if got := r.sh("ls /tmp/gone 2>&1 || true"); !strings.Contains(got, "No such file") {
		t.Errorf("container layer survived recreate: %q", got)
	}
}

// A newer desktop copies its runner beside the old one while a session runs under the old one. The
// session keeps going; the new version starts its own daemon.
func TestCompleteRunnerUpdateSideBySide(t *testing.T) {
	flowtest.Complete(t)
	r := newRig(t, debianGit(), "v1")
	buildImage(t, r.d, r.h.Image)
	ct := ctx(t)
	if _, err := r.m.Start(ct, r.h.ID); err != nil {
		t.Fatal(err)
	}
	cl, err := r.m.Client(ct, r.h.ID)
	if err != nil {
		t.Fatal(err)
	}
	if _, err := cl.Start(ct, runnertest.PipeSpec("old", "sleep 60")); err != nil {
		t.Fatal(err)
	}
	m2 := r.manager("v2")
	defer m2.Close()
	if info, err := m2.Start(ct, r.h.ID); err != nil || info.State != hosts.StateConnected {
		t.Fatalf("v2 Start = %+v, %v", info, err)
	}
	if got := r.sh("ls /opt/kira/runner && readlink /opt/kira/bin/kira-runner"); got != "v1\nv2\n/opt/kira/runner/v2/kira-runner" {
		t.Errorf("runner layout = %q", got)
	}
	list, err := cl.List(ct)
	if err != nil || len(list) != 1 || !list[0].Running {
		t.Fatalf("v1 session after update = %+v, %v", list, err)
	}
}

// Stopping the container takes the host offline; starting it brings the link back.
func TestCompleteStopThenReconnect(t *testing.T) {
	flowtest.Complete(t)
	r := newRig(t, debianGit(), "t1")
	buildImage(t, r.d, r.h.Image)
	if _, err := r.m.Start(ctx(t), r.h.ID); err != nil {
		t.Fatal(err)
	}
	if err := r.containers("t1").Stop(ctx(t), r.h.ID); err != nil {
		t.Fatal(err)
	}
	runnertest.WaitFor(t, 2*time.Minute, "host offline", func() bool {
		s := r.m.Info(r.h.ID).State
		return s == hosts.StateOffline || s == hosts.StateReconnecting
	})
	// The container stays down: a Manager start brings it up and the old client reconnects.
	if info, err := r.m.Start(ctx(t), r.h.ID); err != nil || info.State != hosts.StateConnected {
		t.Fatalf("Start after stop = %+v, %v", info, err)
	}
	out, exits := runPipe(t, r, "s2", "echo back")
	if len(exits) != 1 || !strings.Contains(out, "back") {
		t.Fatalf("session after reconnect: %q %+v", out, exits)
	}
}

// Alpine ships busybox adduser and no useradd: the user layer still gives uid 1000, and the static
// runner runs on musl. Plain alpine has no git, so the check fails after the host is up.
func TestCompleteAlpine(t *testing.T) {
	flowtest.Complete(t)
	r := newRig(t, hosts.ImageSpec{Kind: hosts.ImageCustom, Base: "mirror.gcr.io/library/alpine:3.22"}, "t1")
	buildImage(t, r.d, r.h.Image)
	_, err := r.m.Start(ctx(t), r.h.ID)
	var ce *dockerhost.CheckError
	if !errors.As(err, &ce) {
		t.Fatalf("Start = %v, want CheckError", err)
	}
	if got := r.sh("id -u && /opt/kira/bin/kira-runner version >/dev/null && echo ok"); got != "1000\nok" {
		t.Errorf("alpine host: %q", got)
	}
}

// An image without git fails the host check and names the tool, curl included when missing too.
func TestCompleteMissingTools(t *testing.T) {
	flowtest.Complete(t)
	r := newRig(t, hosts.ImageSpec{Kind: hosts.ImageCustom, Base: debianBase}, "t1")
	buildImage(t, r.d, r.h.Image)
	info, err := r.m.Start(ctx(t), r.h.ID)
	var ce *dockerhost.CheckError
	if !errors.As(err, &ce) || info.State != hosts.StateError {
		t.Fatalf("Start = %+v, %v; want CheckError", info, err)
	}
	if strings.Join(ce.Missing, ",") != "git,curl" || !strings.Contains(info.Reason, "git") {
		t.Errorf("missing %v, reason %q", ce.Missing, info.Reason)
	}
}

// A login shell in a host keeps the image PATH: /etc/profile resets it, /etc/profile.d/kira.sh
// restores /opt/kira/bin, so kira-git resolves on Debian and on Alpine.
func TestCompleteLoginPath(t *testing.T) {
	flowtest.Complete(t)
	for name, img := range map[string]hosts.ImageSpec{
		"debian": debianGit(),
		"alpine": {Kind: hosts.ImageCustom, Base: "mirror.gcr.io/library/alpine:3.22"},
	} {
		t.Run(name, func(t *testing.T) {
			r := newRig(t, img, "t1")
			buildImage(t, r.d, r.h.Image)
			// Alpine has no git: Start still brings the container up, then fails the check.
			_, _ = r.m.Start(ctx(t), r.h.ID)
			if got := r.sh("sh -l -c 'command -v kira-git'"); got != "/opt/kira/bin/kira-git" {
				t.Errorf("login shell kira-git = %q", got)
			}
		})
	}
}
