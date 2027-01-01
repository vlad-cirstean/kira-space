package dockerhost_test

import (
	"bytes"
	"context"
	"os/exec"
	"strings"
	"testing"
	"time"

	"github.com/moby/moby/client"

	flowrig "github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/hosts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/hosts/dockerhost"
)

const debianBase = "mirror.gcr.io/library/debian:trixie-slim"

// buildImage runs the layered build against the real engine and removes the layers it made.
func buildImage(t *testing.T, d *flowrig.Docker, spec hosts.ImageSpec) dockerhost.Image {
	t.Helper()
	ctx, cancel := context.WithTimeout(context.Background(), 10*time.Minute)
	defer cancel()
	var log bytes.Buffer
	img, err := (&dockerhost.Builder{Engine: dockerhost.CLI{}}).Ensure(ctx, spec, &log)
	if err != nil {
		t.Fatalf("build: %v\n%s", err, log.String())
	}
	t.Cleanup(func() {
		for i := len(img.Layers) - 1; i >= 0; i-- {
			if l := img.Layers[i]; l.Built && l.Name != "base" {
				_, _ = d.Cli.ImageRemove(context.Background(), l.Ref, client.ImageRemoveOptions{Force: true})
			}
		}
	})
	return img
}

// General suite: a custom host on debian with a setup script gets the three layers, and the final
// image runs git from the script layer, has user uid 1000 and the runner dir.
func TestBuildCustomImage(t *testing.T) {
	d := flowrig.RequireDocker(t)
	img := buildImage(t, d, hosts.ImageSpec{
		Kind: hosts.ImageCustom, Base: debianBase,
		SetupScript: "apt-get update && apt-get install -y --no-install-recommends git curl ca-certificates",
	})
	if len(img.Layers) != 3 {
		t.Fatalf("layers = %+v, want base, setup, user", img.Layers)
	}
	out, err := exec.Command("docker", "run", "--rm", "--entrypoint", "sh", img.Ref, "-c",
		"git --version && curl --version | head -1 && getent passwd 1000 && test -w /opt/kira/bin && test -w /kira/work").CombinedOutput()
	if err != nil {
		t.Fatalf("probe: %v\n%s", err, out)
	}
	if !strings.Contains(string(out), "git version") || !strings.Contains(string(out), ":1000:") {
		t.Fatalf("probe output: %s", out)
	}
}
