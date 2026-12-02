package gitclient

import (
	"context"
	"os"
	"os/exec"
	"path/filepath"
	"runtime"
	"strings"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/cliprobe"
	"github.com/kirathecat/kira-studio/internal/toolexec"
)

// RequiredVersion is the hard floor (docs/HISTORY.md (v1.3), "The user's own Git, at 2.38 or newer") —
// `git merge-tree --write-tree` (2.38) is what a later phase's conflict prediction needs to be
// exact rather than heuristic.
const RequiredVersion = "2.38.0"

// GitPathSettingID is the settings key GitStatus.SettingID names — `git-core`'s SETTINGS schema
// key verbatim (packages/git-core/src/settings/schema.ts), kept here as a literal rather than
// imported (Go cannot import TypeScript; OQ-2 defers real settings-surface integration).
const GitPathSettingID = "git.path"

// GitStatus is the blocking-state discriminant — the wire shape crossing as 'app.init's `git`
// field, structurally matching @kira/git-ipc's own GitStatus union (contract.ts) field-for-field;
// git-ui's GitBlockedPanel.vue/gitBlockedCopy.ts already render every non-"ok" Kind unchanged.
// Every field below is used by exactly one Kind — see gitBlockedCopy.ts's own switch for which.
type GitStatus struct {
	Kind      string   `json:"kind"` // "ok" | "notFound" | "tooOld" | "unusable"
	Path      string   `json:"path,omitempty"`
	Version   string   `json:"version,omitempty"`
	Probed    []string `json:"probed,omitempty"`
	Detected  string   `json:"detected,omitempty"`
	Required  string   `json:"required,omitempty"`
	SettingID string   `json:"settingId,omitempty"`
	Reason    string   `json:"reason,omitempty"`
}

// clToolsShim is the Xcode Command Line Tools' own git shim — the one path D3's own trap is
// about. It is filepath.Clean'd on both sides of every comparison below so a caller-supplied
// git.path of "/usr/bin/git/" or similar still matches.
const clToolsShim = "/usr/bin/git"

// darwinLocator implements the exact probe order: git.path setting -> PATH ->
// /opt/homebrew/bin -> /usr/local/bin -> /usr/bin/git. A PATH resolution that lands on the CL
// Tools shim is deliberately NOT accepted at the PATH step (unlike every other step, which
// accepts its candidate immediately) — it falls through to the final, xcode-select-gated step
// instead, so the shim is never treated as "found via PATH" without that gate having run. This is
// what keeps the probe order itself the single place that decides whether the shim gets spawned
// at all, rather than an incidental PATH hit bypassing the gate.
type darwinLocator struct {
	lookPath      func(string) (string, error)
	stat          func(string) (os.FileInfo, error)
	cltsInstalled func() bool
}

// NewDarwinLocator returns the real macOS Locator: exec.LookPath, os.Stat, and a real
// `xcode-select -p` probe for the Command Line Tools gate.
func NewDarwinLocator() cliprobe.Locator {
	return &darwinLocator{lookPath: exec.LookPath, stat: os.Stat, cltsInstalled: commandLineToolsInstalled}
}

// commandLineToolsInstalled runs `xcode-select -p` — not a git command, so this carries none of
// clToolsShim's own risk. Exit 0 means CL Tools (or a full Xcode install) is present; exit 2 means
// it is not. Any other failure (xcode-select itself missing, which would be unusual) is treated
// as "not installed" — the safe direction, since the alternative is spawning the shim blind.
func commandLineToolsInstalled() bool {
	return exec.Command("xcode-select", "-p").Run() == nil
}

func (l *darwinLocator) Locate(configuredPath string) (string, []string, bool) {
	var probed []string

	if configuredPath != "" {
		probed = append(probed, configuredPath)
		if toolexec.IsExecutable(l.stat, configuredPath) {
			return configuredPath, probed, true
		}
	}

	// A PATH hit on the CL Tools shim counts as a miss: the gated step below decides on it.
	lookPath := func(name string) (string, error) {
		resolved, err := l.lookPath(name)
		if err == nil && filepath.Clean(resolved) == clToolsShim {
			return "", exec.ErrNotFound
		}
		return resolved, err
	}
	path, more, found := cliprobe.PathLocator{
		Name: "git", Candidates: cliprobe.HomebrewPaths("git"), LookPath: lookPath, Stat: l.stat,
	}.Locate("")
	probed = append(probed, more...)
	if found {
		return path, probed, true
	}

	if l.cltsInstalled() {
		probed = append(probed, clToolsShim)
		if toolexec.IsExecutable(l.stat, clToolsShim) {
			return clToolsShim, probed, true
		}
	} else {
		probed = append(probed, clToolsShim+" (skipped: Xcode Command Line Tools not installed)")
	}

	return "", probed, false
}

// unsupportedLocator is D3's explicit non-macOS case: "Windows/Linux ... returning a 'platform
// not supported yet' error" rather than attempting (and silently misbehaving on) a probe order
// designed around macOS's own filesystem layout.
type unsupportedLocator struct{ platform string }

func (u unsupportedLocator) Locate(string) (string, []string, bool) {
	return "", []string{"git discovery is not implemented on " + u.platform + " yet"}, false
}

// NewPlatformLocator selects D3's named per-platform strategy on runtime.GOOS — only darwin is
// implemented (docs/HISTORY.md (v1.3), "macOS only").
func NewPlatformLocator() cliprobe.Locator {
	if runtime.GOOS == "darwin" {
		return NewDarwinLocator()
	}
	return unsupportedLocator{platform: runtime.GOOS}
}

// NewHostLocator is the locator for builds that run real git off macOS, the -tags server sandbox
// build and the flow-test harness: the macOS probe order on darwin, the configured path then PATH
// elsewhere. Never used by a shipped build.
func NewHostLocator() cliprobe.Locator {
	if runtime.GOOS == "darwin" {
		return NewDarwinLocator()
	}
	return cliprobe.NewPathLocator("git")
}

// discoveryTTL bounds how long a resolved GitStatus is trusted before Status re-probes — long
// enough that app.init and a repo.open moments later share one probe (the version check is a
// real spawn), short enough that installing/upgrading git and switching back to this app picks it
// up within a session without a restart.
const discoveryTTL = 30 * time.Second

// Discovery is D3 end to end: Locate a candidate, run --version on it, and classify the result
// into GitStatus — cached per configuredPath for discoveryTTL via the Clock, so a fake clock can
// prove both "cached within the window" and "re-probed after it" without a real sleep.
type Discovery struct {
	locator cliprobe.Locator
	runner  Runner
	cache   *cliprobe.Cache[GitStatus]
}

// NewDiscovery constructs a Discovery over the given Locator/Runner/Clock — all three D2 seams,
// so a test can fake any combination independently.
func NewDiscovery(locator cliprobe.Locator, runner Runner, clock cliprobe.Clock) *Discovery {
	return &Discovery{
		locator: locator, runner: runner,
		cache: cliprobe.NewCache(clock, func(GitStatus) time.Duration { return discoveryTTL }),
	}
}

// Status resolves and classifies git for configuredPath (the git.path setting's current value,
// "" meaning "use discovery" — OQ-2), reusing a cached result within discoveryTTL.
func (d *Discovery) Status(ctx context.Context, configuredPath string) GitStatus {
	return d.cache.Get(ctx, configuredPath, func(ctx context.Context) GitStatus { return d.probe(ctx, configuredPath) })
}

// versionProbeTimeout bounds the --version probe: the caller's own ctx has no
// deadline of its own (a request context is undeadlined), so without this a wedged
// binary — the exact macOS Command Line Tools trap darwinLocator's own gate exists to route
// around — would hang app.init for as long as the extension is willing to wait.
const versionProbeTimeout = 5 * time.Second

func (d *Discovery) probe(ctx context.Context, configuredPath string) GitStatus {
	path, probed, found := d.locator.Locate(configuredPath)
	if !found {
		return GitStatus{Kind: "notFound", Probed: probed}
	}

	res, fault, err := cliprobe.Step(ctx, versionProbeTimeout, func(ctx context.Context) (cliprobe.Output, error) {
		res, err := Run(ctx, d.runner, path, Spec{Args: []string{"--version"}, ReadOnly: true})
		return cliprobe.Output{Stdout: res.Stdout, Stderr: res.Stderr, ExitCode: res.ExitCode}, err
	})
	switch fault {
	case cliprobe.FaultTimeout:
		return GitStatus{Kind: "unusable", Path: path, Reason: cliprobe.TimeoutReason("git --version", versionProbeTimeout)}
	case cliprobe.FaultCancelled:
		return GitStatus{Kind: "unusable", Path: path, Reason: cliprobe.ReasonCancelled}
	case cliprobe.FaultStart:
		return GitStatus{Kind: "unusable", Path: path, Reason: err.Error()}
	case cliprobe.FaultExit:
		return GitStatus{Kind: "unusable", Path: path, Reason: strings.TrimSpace(string(res.Stderr))}
	}
	version, ok := cliprobe.ParseVersionLine(string(res.Stdout), "git")
	if !ok {
		return GitStatus{
			Kind: "unusable", Path: path,
			Reason: "could not parse `git --version` output: " + strings.TrimSpace(string(res.Stdout)),
		}
	}
	if cliprobe.VersionLess(version, RequiredVersion) {
		return GitStatus{
			Kind: "tooOld", Path: path, Detected: version, Required: RequiredVersion,
			SettingID: GitPathSettingID,
		}
	}
	return GitStatus{Kind: "ok", Path: path, Version: version}
}
