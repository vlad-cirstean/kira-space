package dockerhost_test

import (
	"strings"
	"testing"
	"time"

	flowrig "github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/hosts"
	"github.com/kirathecat/kira-studio/internal/runner/journal"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
	"github.com/kirathecat/kira-studio/internal/runner/runnertest"
)

// runPipe runs script as a pipe session through the host's client and returns its output and exit.
func runPipe(t *testing.T, r *rig, id, script string) (string, []*proto.ExitPayload) {
	t.Helper()
	c := ctx(t)
	cl, err := r.m.Client(c, r.h.ID)
	if err != nil {
		t.Fatal(err)
	}
	if _, err := cl.Start(c, runnertest.PipeSpec(id, script)); err != nil {
		t.Fatal(err)
	}
	led := &runnertest.Ledger{}
	s, err := cl.Open(id, led)
	if err != nil {
		t.Fatal(err)
	}
	select {
	case <-s.Done():
	case <-time.After(time.Minute):
		t.Fatalf("session %s never ended", id)
	}
	return strings.Join(led.Texts(journal.KindLine), "\n"), led.Exits()
}

// General suite: build a git+curl image, start the host (create, runner copy-in, start, check),
// and run a session over `docker exec -i`. It sees the host user, git, and the work volume.
func TestHostSessionOverExec(t *testing.T) {
	flowrig.RequireDocker(t)
	r := newRig(t, debianGit(), "t1")
	img := buildImage(t, r.d, r.h.Image)
	_ = img
	info, err := r.m.Start(ctx(t), r.h.ID)
	if err != nil || info.State != hosts.StateConnected {
		t.Fatalf("Start = %+v, %v", info, err)
	}
	out, exits := runPipe(t, r, "s1", "id -u; pwd; git --version; echo $HOME; /opt/kira/bin/kira-runner version")
	if len(exits) != 1 || exits[0].Code != 0 {
		t.Fatalf("exits = %+v, output %q", exits, out)
	}
	for _, want := range []string{"1000", "/kira/work", "git version", "/home/kira"} {
		if !strings.Contains(out, want) {
			t.Errorf("output lacks %q: %q", want, out)
		}
	}
}
