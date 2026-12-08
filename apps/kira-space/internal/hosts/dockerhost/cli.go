package dockerhost

import (
	"bytes"
	"context"
	"errors"
	"fmt"
	"io"
	"os"
	"os/exec"
	"strings"
)

// ErrNoCLI is the host check's named reason when `docker` is not on PATH.
var ErrNoCLI = errors.New("docker CLI not found")

// CLI runs the docker command line. Env adds DOCKER_HOST or DOCKER_CONTEXT so it reaches the same
// engine as Kira's API client; the CLI reads its own credentials, Kira never does.
type CLI struct {
	Bin string   // default "docker"
	Env []string // appended to the process environment
}

func (c CLI) command(ctx context.Context, args ...string) (*exec.Cmd, error) {
	bin := c.Bin
	if bin == "" {
		bin = "docker"
	}
	path, err := exec.LookPath(bin)
	if err != nil {
		return nil, ErrNoCLI
	}
	cmd := exec.CommandContext(ctx, path, args...)
	cmd.Env = append(os.Environ(), c.Env...)
	return cmd, nil
}

func (c CLI) HasImage(ctx context.Context, ref string) (bool, error) {
	cmd, err := c.command(ctx, "image", "inspect", "--format", "{{.Id}}", ref)
	if err != nil {
		return false, err
	}
	var stderr bytes.Buffer
	cmd.Stderr = &stderr
	err = cmd.Run()
	switch {
	case err == nil:
		return true, nil
	case strings.Contains(stderr.String(), "No such image"):
		return false, nil
	}
	return false, fmt.Errorf("docker image inspect %s: %s", ref, strings.TrimSpace(stderr.String()))
}

func (c CLI) Pull(ctx context.Context, ref string, log io.Writer) error {
	return c.stream(ctx, log, "pull", ref)
}

func (c CLI) Build(ctx context.Context, dir, tag string, log io.Writer) error {
	return c.stream(ctx, log, "build", "--progress=plain", "--tag", tag, "--file", dir+"/Dockerfile", dir)
}

func (c CLI) stream(ctx context.Context, log io.Writer, args ...string) error {
	cmd, err := c.command(ctx, args...)
	if err != nil {
		return err
	}
	cmd.Stdout, cmd.Stderr = log, log
	if err := cmd.Run(); err != nil {
		return fmt.Errorf("docker %s: %w", args[0], err)
	}
	return nil
}
