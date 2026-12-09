package dockerhost

import (
	"archive/tar"
	"bytes"
	"context"
	"errors"
	"fmt"
	"slices"
	"strings"
	"time"

	cerrdefs "github.com/containerd/errdefs"
	"github.com/moby/moby/api/types/container"
	"github.com/moby/moby/api/types/mount"
	"github.com/moby/moby/client"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/hosts"
	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/runner/transport"
)

// Container layout, shared with the image (user.Dockerfile) and the runner.
const (
	workDir   = "/kira/work"
	homeDir   = "/home/kira"
	optDir    = "/opt/kira"
	hostUID   = 1000
	userArg   = "1000:1000"
	idleCmd   = optDir + "/bin/kira-runner"
	stopAfter = 10
)

// Labels on containers and volumes Kira owns. The Docker restore tracker skips `kira.host`.
const (
	LabelHost  = "kira.host"
	LabelSpace = "kira.space"
)

// API is the engine client the lifecycle uses; *client.Client satisfies it.
type API interface {
	ContainerCreate(ctx context.Context, o client.ContainerCreateOptions) (client.ContainerCreateResult, error)
	ContainerStart(ctx context.Context, id string, o client.ContainerStartOptions) (client.ContainerStartResult, error)
	ContainerStop(ctx context.Context, id string, o client.ContainerStopOptions) (client.ContainerStopResult, error)
	ContainerRemove(ctx context.Context, id string, o client.ContainerRemoveOptions) (client.ContainerRemoveResult, error)
	ContainerInspect(ctx context.Context, id string, o client.ContainerInspectOptions) (client.ContainerInspectResult, error)
	CopyToContainer(ctx context.Context, id string, o client.CopyToContainerOptions) (client.CopyToContainerResult, error)
	VolumeCreate(ctx context.Context, o client.VolumeCreateOptions) (client.VolumeCreateResult, error)
	VolumeRemove(ctx context.Context, id string, o client.VolumeRemoveOptions) (client.VolumeRemoveResult, error)
	ImageInspect(ctx context.Context, ref string, o ...client.ImageInspectOption) (client.ImageInspectResult, error)
}

// Runner is the kira-runner a container gets: its version, and where the bundled binary for a
// container's OS and architecture lives (Contents/Resources/runner/<os>-<arch>/kira-runner).
type Runner struct {
	Version string
	Binary  func(goos, goarch string) (string, error)
}

// CheckError names what the image lacks: a host runs git for the agent, curl and env for hooks.
type CheckError struct{ Missing []string }

func (e *CheckError) Error() string {
	return "image has no " + strings.Join(e.Missing, ", ")
}

// Status is what the engine says about a host's container.
type Status = hosts.ContainerStatus

// Containers runs a host's one container: volumes, create, runner copy-in, start, stop, check.
type Containers struct {
	API    API
	CLI    CLI
	Runner Runner
}

// ContainerName is the container of host id.
func ContainerName(hostID string) string { return "kira-host-" + hostID }

func volumeNames(hostID string) (work, home string) {
	return ContainerName(hostID) + "-work", ContainerName(hostID) + "-home"
}

func engineErr(err error) error {
	if client.IsErrConnectionFailed(err) {
		return fmt.Errorf("%w: %v", hosts.ErrEngineDown, err)
	}
	return err
}

// Status inspects the container; an absent one is not an error.
func (c Containers) Status(ctx context.Context, hostID string) (Status, error) {
	res, err := c.API.ContainerInspect(ctx, ContainerName(hostID), client.ContainerInspectOptions{})
	switch {
	case err == nil:
		st := Status{Exists: true, Running: res.Container.State != nil && res.Container.State.Running}
		if res.Container.Config != nil {
			st.Image = res.Container.Config.Image
		}
		return st, nil
	case cerrdefs.IsNotFound(err):
		return Status{}, nil
	}
	return Status{}, engineErr(err)
}

// Ensure leaves the container running with the runner installed. A missing container is created
// from imageRef; an existing one keeps its image (recreate is its own step) and is started when
// stopped.
func (c Containers) Ensure(ctx context.Context, hostID, imageRef string) (Status, error) {
	st, err := c.Status(ctx, hostID)
	if err != nil {
		return st, err
	}
	if !st.Exists {
		if err := c.create(ctx, hostID, imageRef); err != nil {
			return st, engineErr(err)
		}
		st.Exists, st.Image = true, imageRef
	}
	if !st.Running {
		if err := c.Install(ctx, hostID); err != nil {
			return st, err
		}
		if _, err := c.API.ContainerStart(ctx, ContainerName(hostID), client.ContainerStartOptions{}); err != nil {
			return st, engineErr(err)
		}
		st.Running = true
		return st, nil
	}
	// Running: a newer desktop may carry a newer runner. Copy it beside the old one.
	if ok, err := c.hasRunner(ctx, hostID); err != nil {
		return st, err
	} else if !ok {
		return st, c.Install(ctx, hostID)
	}
	return st, nil
}

func (c Containers) create(ctx context.Context, hostID, imageRef string) error {
	work, home := volumeNames(hostID)
	labels := map[string]string{LabelHost: hostID, LabelSpace: "1"}
	for _, v := range []string{work, home} {
		if _, err := c.API.VolumeCreate(ctx, client.VolumeCreateOptions{Name: v, Labels: labels}); err != nil {
			return fmt.Errorf("volume %s: %w", v, err)
		}
	}
	img, err := c.API.ImageInspect(ctx, imageRef)
	if err != nil {
		return fmt.Errorf("image %s: %w", imageRef, err)
	}
	path := optDir + "/bin"
	if img.Config != nil {
		for _, e := range img.Config.Env {
			if v, ok := strings.CutPrefix(e, "PATH="); ok {
				path += ":" + v
			}
		}
	}
	useInit := true
	_, err = c.API.ContainerCreate(ctx, client.ContainerCreateOptions{
		Name: ContainerName(hostID),
		Config: &container.Config{
			Image: imageRef, User: userArg, WorkingDir: workDir, Cmd: []string{idleCmd, "idle"},
			Env:    []string{"HOME=" + homeDir, "USER=kira", "PATH=" + path},
			Labels: labels,
		},
		HostConfig: &container.HostConfig{
			Init: &useInit,
			Mounts: []mount.Mount{
				{Type: mount.TypeVolume, Source: work, Target: workDir},
				{Type: mount.TypeVolume, Source: home, Target: homeDir},
			},
		},
	})
	return err
}

// runnerPath is where one runner version lives; versions sit side by side.
func (c Containers) runnerPath() string {
	return optDir + "/runner/" + c.Runner.Version + "/kira-runner"
}

func (c Containers) hasRunner(ctx context.Context, hostID string) (bool, error) {
	_, err := c.CLI.Output(ctx, "exec", ContainerName(hostID), "test", "-x", c.runnerPath())
	var exit *CommandError
	switch {
	case err == nil:
		return true, nil
	case errors.As(err, &exit) && exit.Code == 1:
		return false, nil
	}
	return false, err
}

// Install copies this runner version into the container (running or not) and points
// /opt/kira/bin/kira-runner and kira-git at it. Older versions stay, so live sessions keep their
// daemon; the new version starts its own.
func (c Containers) Install(ctx context.Context, hostID string) error {
	res, err := c.API.ContainerInspect(ctx, ContainerName(hostID), client.ContainerInspectOptions{})
	if err != nil {
		return engineErr(err)
	}
	img, err := c.API.ImageInspect(ctx, res.Container.Image)
	if err != nil {
		return fmt.Errorf("image of %s: %w", ContainerName(hostID), err)
	}
	if img.Os != "linux" {
		return fmt.Errorf("container image is %s/%s, hosts run linux", img.Os, img.Architecture)
	}
	bin, err := c.Runner.Binary(img.Os, img.Architecture)
	if err != nil {
		return fmt.Errorf("runner for %s/%s: %w", img.Os, img.Architecture, err)
	}
	archive, err := runnerArchive(c.Runner.Version, bin)
	if err != nil {
		return err
	}
	_, err = c.API.CopyToContainer(ctx, ContainerName(hostID), client.CopyToContainerOptions{
		DestinationPath: "/", Content: archive, AllowOverwriteDirWithFile: false,
	})
	return engineErr(err)
}

// runnerArchive is the tar `CopyToContainer` unpacks at /: the binary under its version, and two
// symlinks to it (kira-git is the same binary, dispatched on argv[0]).
func runnerArchive(version, binPath string) (*bytes.Reader, error) {
	body, err := fileservice.Host().ReadFile(binPath)
	if err != nil {
		return nil, err
	}
	var buf bytes.Buffer
	tw := tar.NewWriter(&buf)
	mod := time.Unix(0, 0)
	hdr := func(h tar.Header) error {
		h.Uid, h.Gid, h.ModTime = hostUID, hostUID, mod
		return tw.WriteHeader(&h)
	}
	target := optDir + "/runner/" + version + "/kira-runner"
	for _, d := range []string{"opt/kira/", "opt/kira/bin/", "opt/kira/runner/", "opt/kira/runner/" + version + "/"} {
		if err := hdr(tar.Header{Typeflag: tar.TypeDir, Name: d, Mode: 0o755}); err != nil {
			return nil, err
		}
	}
	if err := hdr(tar.Header{Typeflag: tar.TypeReg, Name: strings.TrimPrefix(target, "/"), Mode: 0o755, Size: int64(len(body))}); err != nil {
		return nil, err
	}
	if _, err := tw.Write(body); err != nil {
		return nil, err
	}
	for _, name := range []string{"kira-runner", "kira-git"} {
		if err := hdr(tar.Header{Typeflag: tar.TypeSymlink, Name: "opt/kira/bin/" + name, Linkname: target, Mode: 0o777}); err != nil {
			return nil, err
		}
	}
	if err := tw.Close(); err != nil {
		return nil, err
	}
	return bytes.NewReader(buf.Bytes()), nil
}

// Check runs after start: the image must have git (the agent works in repos), curl (the hook shim
// posts with it) and env (husky and most hooks start with #!/usr/bin/env). It names every missing
// tool.
func (c Containers) Check(ctx context.Context, hostID string) error {
	out, err := c.CLI.Output(ctx, "exec", "-u", userArg, ContainerName(hostID), "sh", "-c",
		`for t in git curl env; do command -v $t >/dev/null 2>&1 || echo $t; done`)
	if err != nil {
		return err
	}
	if missing := strings.Fields(out); len(missing) > 0 {
		return &CheckError{Missing: missing}
	}
	return nil
}

// Stop stops the container, leaving it and its volumes. Absent is fine.
func (c Containers) Stop(ctx context.Context, hostID string) error {
	secs := stopAfter
	_, err := c.API.ContainerStop(ctx, ContainerName(hostID), client.ContainerStopOptions{Timeout: &secs})
	if err != nil && !cerrdefs.IsNotFound(err) {
		return engineErr(err)
	}
	return nil
}

// Remove deletes the container. Volumes stay (recreate keeps the agent signed in and the work)
// unless withVolumes, which is removing the host.
func (c Containers) Remove(ctx context.Context, hostID string, withVolumes bool) error {
	_, err := c.API.ContainerRemove(ctx, ContainerName(hostID), client.ContainerRemoveOptions{Force: true})
	if err != nil && !cerrdefs.IsNotFound(err) {
		return engineErr(err)
	}
	if !withVolumes {
		return nil
	}
	work, home := volumeNames(hostID)
	for _, v := range []string{work, home} {
		if _, err := c.API.VolumeRemove(ctx, v, client.VolumeRemoveOptions{Force: true}); err != nil && !cerrdefs.IsNotFound(err) {
			return engineErr(err)
		}
	}
	return nil
}

// Transport is `docker exec -i` into the container, running this version's runner in --stdio mode
// with its state on the work volume. Agents live in the daemon, so they outlive the exec.
func (c Containers) Transport(hostID, label string) transport.ProcStdio {
	return c.transportOf(hostID, label, c.Runner.Version)
}

// transportOf is Transport to the daemon of runner version ver, which Install left in the
// container.
func (c Containers) transportOf(hostID, label, ver string) transport.ProcStdio {
	bin := c.CLI.Bin
	if bin == "" {
		bin = "docker"
	}
	return transport.ProcStdio{
		Argv: []string{bin, "exec", "-i", "-u", userArg, ContainerName(hostID), optDir + "/runner/" + ver + "/kira-runner", "--stdio", "--state", workDir + "/runner/" + ver},
		Env:  c.CLI.Env,
		Tag:  "docker:" + label,
	}
}

// LiveVersions lists the runner versions whose daemon holds a running session, from
// `kira-runner list` over the work volume's runner home. It fails when a daemon does not
// answer: that daemon may hold agents.
func (c Containers) LiveVersions(ctx context.Context, hostID string) ([]string, error) {
	out, err := c.CLI.Output(ctx, "exec", "-u", userArg, ContainerName(hostID), c.runnerPath(), "list", "--home", workDir+"/runner")
	if err != nil {
		return nil, err
	}
	var vs []string
	for _, line := range strings.Split(out, "\n") {
		if f := strings.Fields(line); len(f) > 0 && !slices.Contains(vs, f[0]) {
			vs = append(vs, f[0])
		}
	}
	return vs, nil
}
