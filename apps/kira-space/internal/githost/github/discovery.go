package github

import (
	"context"
	"strings"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/cliprobe"
)

// Discovery locates gh, runs --version then `gh auth status --hostname <host>`, and classifies into Status, cached per host
// with an asymmetric TTL via the Clock so a fake clock proves both directions.
type Discovery struct {
	locator cliprobe.Locator
	runner  Runner
	cache   *cliprobe.Cache[Status]
}

// NewDiscovery constructs a Discovery over the given Locator/Runner/Clock.
func NewDiscovery(locator cliprobe.Locator, runner Runner, clock cliprobe.Clock) *Discovery {
	return &Discovery{locator: locator, runner: runner, cache: cliprobe.NewCache(clock, cliprobe.Asymmetric(Status.OK))}
}

// Status resolves and classifies gh's auth state for host, cached within an asymmetric TTL.
func (d *Discovery) Status(ctx context.Context, host string) Status {
	return d.cache.Get(ctx, host, func(ctx context.Context) Status { return d.probe(ctx, host) })
}

// Forget drops the cached probe of host, so the next Status asks gh again.
func (d *Discovery) Forget(host string) { d.cache.Forget(host) }

// Hosts returns every host probed to "ok", so a GHES host that answered once is recognised on later calls.
func (d *Discovery) Hosts(_ context.Context) []string { return d.cache.Keys(Status.OK) }

// probe runs Locate, `gh --version`, `gh auth status --hostname <host>`, then classify. No CLT-shim gate and no version floor
// (every call used is stable since gh 1.0).
func (d *Discovery) probe(ctx context.Context, host string) Status {
	path, probed, found := d.locator.Locate("")
	if !found {
		return Status{
			Kind: KindNotFound, Host: host, Probed: probed,
			Reason: "GitHub CLI is unavailable — install `gh` to see pull request status",
		}
	}
	step := func(args []string, timeout time.Duration) (Result, cliprobe.Fault, error) {
		out, fault, err := cliprobe.Step(ctx, timeout, func(ctx context.Context) (cliprobe.Output, error) {
			res, err := d.runner.Run(ctx, path, Spec{Args: args, Timeout: timeout})
			return cliprobe.Output{Stdout: res.Stdout, Stderr: res.Stderr, ExitCode: res.ExitCode}, err
		})
		return Result{Stdout: out.Stdout, Stderr: out.Stderr, ExitCode: out.ExitCode}, fault, err
	}
	notFound := func(reason string) Status {
		return Status{Kind: KindNotFound, Host: host, Path: path, Reason: reason}
	}

	res, fault, err := step([]string{"--version"}, versionProbeTimeout)
	switch fault {
	case cliprobe.FaultTimeout:
		return notFound(cliprobe.TimeoutReason("gh --version", versionProbeTimeout))
	case cliprobe.FaultCancelled:
		return notFound(cliprobe.ReasonCancelled)
	case cliprobe.FaultStart:
		return notFound("gh could not be started: " + err.Error())
	case cliprobe.FaultExit:
		return notFound("gh could not be started")
	}
	version, ok := cliprobe.ParseVersionLine(string(res.Stdout), "gh")
	if !ok {
		return notFound("gh did not report a version")
	}

	authRes, fault, err := step([]string{"auth", "status", "--hostname", host}, authProbeTimeout)
	switch fault {
	case cliprobe.FaultTimeout:
		return notFound(cliprobe.TimeoutReason("gh auth status", authProbeTimeout))
	case cliprobe.FaultCancelled:
		return notFound(cliprobe.ReasonCancelled)
	case cliprobe.FaultStart:
		return notFound("gh could not be started: " + err.Error())
	case cliprobe.FaultExit:
		return Status{
			Kind: KindUnauthenticated, Host: host, Path: path, Version: version,
			Reason: "not logged in to " + host + " — run `gh auth login`",
		}
	}

	account := parseGhAuthAccount(string(authRes.Stdout) + string(authRes.Stderr))
	return Status{Kind: KindOK, Host: host, Path: path, Version: version, Account: account}
}

// parseGhAuthAccount extracts the account from the `gh auth status` line "Logged in to github.com account octocat (keyring)".
// Best-effort and informational: an unrecognised format leaves it empty.
func parseGhAuthAccount(output string) string {
	for _, line := range strings.Split(output, "\n") {
		line = strings.TrimSpace(line)
		idx := strings.Index(line, "account ")
		if idx < 0 {
			continue
		}
		rest := strings.TrimSpace(line[idx+len("account "):])
		fields := strings.Fields(rest)
		if len(fields) > 0 {
			return fields[0]
		}
	}
	return ""
}
