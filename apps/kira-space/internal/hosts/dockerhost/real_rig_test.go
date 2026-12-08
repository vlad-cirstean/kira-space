package dockerhost_test

import (
	"context"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/moby/moby/client"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/hosts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/hosts/dockerhost"
	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/internal/runner/runnertest"
)

const gitCurl = "apt-get update && apt-get install -y --no-install-recommends git curl ca-certificates"

var (
	runnerMu   sync.Mutex
	runnerBins = map[string]string{}
)

// runnerBinary cross-builds the runner for the container's architecture, once per process.
func runnerBinary(goos, goarch string) (string, error) {
	runnerMu.Lock()
	defer runnerMu.Unlock()
	key := goos + "-" + goarch
	if p, ok := runnerBins[key]; ok {
		return p, nil
	}
	dir, err := os.MkdirTemp("", "kira-runner-"+key)
	if err != nil {
		return "", err
	}
	out := filepath.Join(dir, "kira-runner")
	cmd := exec.Command("go", "build", "-o", out, "github.com/kirathecat/kira-studio/apps/kira-space/cmd/kira-runner")
	cmd.Env = append(os.Environ(), "CGO_ENABLED=0", "GOOS="+goos, "GOARCH="+goarch)
	if b, err := cmd.CombinedOutput(); err != nil {
		return "", fmt.Errorf("build runner: %v\n%s", err, b)
	}
	runnerBins[key] = out
	return out, nil
}

// conn is the test engine as a dockerhost.Connection.
type conn struct{ d *flowharness.Docker }

func (c conn) APIClient() (*client.Client, error) { return c.d.Cli, nil }
func (c conn) CLIEnv() ([]string, error)          { return []string{"DOCKER_HOST=" + c.d.Host, "DOCKER_CONTEXT="}, nil }

type oneHost struct{ h hosts.Host }

func (o oneHost) Get(string) (hosts.Host, error) { return o.h, nil }

// rig is one real host: its record, a Manager over the Docker Backend, and cleanup of everything
// it created.
type rig struct {
	t   *testing.T
	d   *flowharness.Docker
	h   hosts.Host
	m   *hosts.Manager
	ver string
}

func newRig(t *testing.T, img hosts.ImageSpec, ver string) *rig {
	t.Helper()
	d := flowharness.RequireDocker(t)
	r := &rig{t: t, d: d, ver: ver, h: hosts.Host{ID: "t" + ids.NewID()[:8], Name: "test", Kind: hosts.KindDocker, Image: img}}
	r.m = r.manager(ver)
	t.Cleanup(func() {
		r.m.Close()
		ctx, cancel := context.WithTimeout(context.Background(), time.Minute)
		defer cancel()
		_ = r.containers(ver).Remove(ctx, r.h.ID, true)
	})
	return r
}

func (r *rig) backend(ver string) *dockerhost.Backend {
	return &dockerhost.Backend{Docker: conn{r.d}, Runner: dockerhost.Runner{Version: ver, Binary: runnerBinary}}
}

func (r *rig) manager(ver string) *hosts.Manager {
	return &hosts.Manager{Hosts: oneHost{r.h}, Backend: r.backend(ver), Seqs: &runnertest.MemStore{}, KiraVersion: ver}
}

func (r *rig) containers(ver string) dockerhost.Containers {
	return dockerhost.Containers{API: r.d.Cli, CLI: dockerhost.CLI{Env: []string{"DOCKER_HOST=" + r.d.Host}}, Runner: dockerhost.Runner{Version: ver, Binary: runnerBinary}}
}

// sh runs script in the host's container as the host user and returns its output.
func (r *rig) sh(script string) string {
	r.t.Helper()
	out, err := exec.Command("docker", "exec", "-u", "1000:1000", dockerhost.ContainerName(r.h.ID), "sh", "-c", script).CombinedOutput()
	if err != nil {
		r.t.Fatalf("exec %q: %v\n%s", script, err, out)
	}
	return strings.TrimSpace(string(out))
}

// ctx is a generous per-step deadline: the first build of a layer pulls and installs packages.
func ctx(t *testing.T) context.Context {
	t.Helper()
	c, cancel := context.WithTimeout(context.Background(), 10*time.Minute)
	t.Cleanup(cancel)
	return c
}

func debianGit() hosts.ImageSpec {
	return hosts.ImageSpec{Kind: hosts.ImageCustom, Base: debianBase, SetupScript: gitCurl}
}
