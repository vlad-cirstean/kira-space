package github

import (
	"context"
	"strings"
	"sync/atomic"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/cliprobe"
)

// Discovery locates gh, runs --version then `gh auth status --hostname <host>`, and classifies into
// Status, cached per host with an asymmetric TTL.
type Discovery struct {
	locator cliprobe.Locator
	runner  Runner
	cache   *cliprobe.Cache[Status]
	// configured holds the hosts `gh auth status` lists, one probe for all of them.
	configured *cliprobe.Cache[[]string]
	warming    atomic.Bool
}

// NewDiscovery builds a Discovery over Locator, Runner and Clock.
func NewDiscovery(locator cliprobe.Locator, runner Runner, clock cliprobe.Clock) *Discovery {
	return &Discovery{
		locator: locator, runner: runner,
		cache:      cliprobe.NewCache(clock, cliprobe.Asymmetric(Status.OK)),
		configured: cliprobe.NewCache(clock, cliprobe.Asymmetric(func(h []string) bool { return len(h) > 0 })),
	}
}

// Status resolves and classifies gh's auth state for host, cached.
func (d *Discovery) Status(ctx context.Context, host string) Status {
	return d.cache.Get(ctx, host, func(ctx context.Context) Status { return d.probe(ctx, host) })
}

// Forget drops host's cached probe.
func (d *Discovery) Forget(host string) { d.cache.Forget(host) }

// Hosts returns every host probed ok.
func (d *Discovery) Hosts(_ context.Context) []string { return d.cache.Keys(Status.OK) }

const configuredKey = "configured"

// ConfiguredHosts lists the hosts `gh` has a login for, from one `gh auth status` without
// --hostname, cached. Output is read, never credentials.
func (d *Discovery) ConfiguredHosts(ctx context.Context) []string {
	return d.configured.Get(ctx, configuredKey, func(ctx context.Context) []string {
		path, _, found := d.locator.Locate("")
		if !found {
			return nil
		}
		out, _, _ := d.step(ctx, path, []string{"auth", "status"}, authProbeTimeout)
		return parseGhAuthHosts(string(out.Stdout) + "\n" + string(out.Stderr))
	})
}

// PeekConfiguredHosts is ConfiguredHosts from the cache only, never running `gh`.
func (d *Discovery) PeekConfiguredHosts() []string {
	h, _ := d.configured.Peek(configuredKey)
	return h
}

// WarmConfiguredHosts refreshes the ConfiguredHosts cache in the background, one probe at a time,
// so offline readers that only peek see the logged-in hosts soon. A fresh cache answers at once.
func (d *Discovery) WarmConfiguredHosts() {
	if !d.warming.CompareAndSwap(false, true) {
		return
	}
	go func() {
		defer d.warming.Store(false)
		d.ConfiguredHosts(context.Background())
	}()
}

// parseGhAuthHosts reads the host header lines of `gh auth status`: unindented, one token, a dot.
func parseGhAuthHosts(output string) []string {
	var hosts []string
	for _, line := range strings.Split(output, "\n") {
		line = strings.TrimRight(line, "\r ")
		if line == "" || line[0] == ' ' || line[0] == '\t' || strings.ContainsAny(line, " \t") || !strings.Contains(line, ".") {
			continue
		}
		hosts = append(hosts, strings.ToLower(line))
	}
	return hosts
}

func (d *Discovery) step(ctx context.Context, path string, args []string, timeout time.Duration) (Result, cliprobe.Fault, error) {
	out, fault, err := cliprobe.Step(ctx, timeout, func(ctx context.Context) (cliprobe.Output, error) {
		res, err := d.runner.Run(ctx, path, Spec{Args: args, Timeout: timeout})
		return cliprobe.Output{Stdout: res.Stdout, Stderr: res.Stderr, ExitCode: res.ExitCode}, err
	})
	return Result{Stdout: out.Stdout, Stderr: out.Stderr, ExitCode: out.ExitCode}, fault, err
}

// probe runs Locate, `gh --version`, `gh auth status --hostname <host>`, then classifies; no
// version floor.
func (d *Discovery) probe(ctx context.Context, host string) Status {
	path, probed, found := d.locator.Locate("")
	if !found {
		return Status{
			Kind: KindNotFound, Host: host, Probed: probed,
			Reason: "GitHub CLI is unavailable — install `gh` to see pull request status",
		}
	}
	step := func(args []string, timeout time.Duration) (Result, cliprobe.Fault, error) {
		return d.step(ctx, path, args, timeout)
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

// parseGhAuthAccount extracts the account from "Logged in to github.com account octocat (keyring)";
// informational, empty if unrecognised.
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
