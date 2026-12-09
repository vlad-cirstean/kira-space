package dockerhost

import (
	"context"
	"io"

	"github.com/moby/moby/client"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/hosts"
	"github.com/kirathecat/kira-studio/internal/runner/transport"
)

// Connection is Kira's Docker connection (internal/docker.Manager): the engine client and the CLI
// environment that reaches the same endpoint. Each call asks again, so a context switch in the UI
// takes effect on the next call.
type Connection interface {
	APIClient() (*client.Client, error)
	CLIEnv() ([]string, error)
}

// Backend is hosts.Backend over Docker.
type Backend struct {
	Docker Connection
	Runner Runner
}

var _ hosts.Backend = (*Backend)(nil)

func (b *Backend) containers() (Containers, error) {
	api, err := b.Docker.APIClient()
	if err != nil {
		return Containers{}, engineErr(err)
	}
	env, err := b.Docker.CLIEnv()
	if err != nil {
		return Containers{}, err
	}
	return Containers{API: api, CLI: CLI{Env: env}, Runner: b.Runner}, nil
}

func (b *Backend) Build(ctx context.Context, h hosts.Host, log io.Writer) (string, error) {
	c, err := b.containers()
	if err != nil {
		return "", err
	}
	img, err := (&Builder{Engine: c.CLI}).Ensure(ctx, h.Image, log)
	return img.Ref, err
}

func (b *Backend) Status(ctx context.Context, h hosts.Host) (hosts.ContainerStatus, error) {
	c, err := b.containers()
	if err != nil {
		return hosts.ContainerStatus{}, err
	}
	return c.Status(ctx, h.ID)
}

// Start creates the container from image when absent, starts it, checks the image has what a
// host needs, and returns the `docker exec -i` transport to its runner.
func (b *Backend) Start(ctx context.Context, h hosts.Host, image string) (transport.Transport, error) {
	c, err := b.containers()
	if err != nil {
		return nil, err
	}
	if _, err := c.Ensure(ctx, h.ID, image); err != nil {
		return nil, err
	}
	if err := c.Check(ctx, h.ID); err != nil {
		return nil, err
	}
	return c.Transport(h.ID, h.Name), nil
}

func (b *Backend) Stop(ctx context.Context, h hosts.Host) error {
	c, err := b.containers()
	if err != nil {
		return err
	}
	return c.Stop(ctx, h.ID)
}

func (b *Backend) Remove(ctx context.Context, h hosts.Host, withVolumes bool) error {
	c, err := b.containers()
	if err != nil {
		return err
	}
	return c.Remove(ctx, h.ID, withVolumes)
}

// LiveVersions lists the runner versions with a live session; a container that does not run has
// none.
func (b *Backend) LiveVersions(ctx context.Context, h hosts.Host) ([]string, error) {
	c, err := b.containers()
	if err != nil {
		return nil, err
	}
	st, err := c.Status(ctx, h.ID)
	if err != nil || !st.Running {
		return nil, err
	}
	return c.LiveVersions(ctx, h.ID)
}

// Reach is the `docker exec -i` transport to the daemon of runner version ver.
func (b *Backend) Reach(h hosts.Host, ver string) transport.Transport {
	return reach{b: b, h: h, ver: ver}
}

// reach resolves the Docker connection on each dial, so a context switch applies to a link that
// redials.
type reach struct {
	b   *Backend
	h   hosts.Host
	ver string
}

func (r reach) Name() string { return "docker:" + r.h.Name + ":" + r.ver }

func (r reach) Dial(ctx context.Context) (transport.Link, error) {
	c, err := r.b.containers()
	if err != nil {
		return nil, err
	}
	return c.transportOf(r.h.ID, r.h.Name, r.ver).Dial(ctx)
}
