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

// RequiredVersion is the hard floor: `git merge-tree --write-tree` (2.38) makes conflict prediction exact.
const RequiredVersion = "2.38.0"

// GitPathSettingID is the settings key GitStatus.SettingID names, a literal because Go cannot import TypeScript.
const GitPathSettingID = "git.path"

// GitStatus is the blocking-state discriminant crossing as 'app.init's `git` field, matching @kira/git-ipc's GitStatus union (contract.ts).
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

// clToolsShim is the Xcode Command Line Tools git shim.
const clToolsShim = "/usr/bin/git"

// darwinLocator probes git.path, PATH, /opt/homebrew/bin, /usr/local/bin, then /usr/bin/git. A PATH hit on the CLT shim
// falls through to the xcode-select-gated step, so the gate runs before the shim is spawned.
type darwinLocator struct {
	lookPath      func(string) (string, error)
	stat          func(string) (os.FileInfo, error)
	cltsInstalled func() bool
}

// NewDarwinLocator returns the real macOS Locator: exec.LookPath, os.Stat, and an `xcode-select -p` probe for the CLT gate.
func NewDarwinLocator() cliprobe.Locator {
	return &darwinLocator{lookPath: exec.LookPath, stat: os.Stat, cltsInstalled: commandLineToolsInstalled}
}

// commandLineToolsInstalled runs `xcode-select -p`, not a git command. Exit 0 means installed, exit 2 not; any other
// failure counts as not installed, the safe direction (the alternative is spawning the shim blind).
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

// unsupportedLocator is the non-macOS case: a "platform not supported yet" error rather than a macOS-shaped probe order.
type unsupportedLocator struct{ platform string }

func (u unsupportedLocator) Locate(string) (string, []string, bool) {
	return "", []string{"git discovery is not implemented on " + u.platform + " yet"}, false
}

// NewPlatformLocator selects the per-platform strategy on runtime.GOOS; only darwin is implemented.
func NewPlatformLocator() cliprobe.Locator {
	if runtime.GOOS == "darwin" {
		return NewDarwinLocator()
	}
	return unsupportedLocator{platform: runtime.GOOS}
}

// NewHostLocator is the locator for builds that run real git off macOS (-tags server sandbox, flow-test harness):
// the macOS probe order on darwin, the configured path then PATH elsewhere. Never used by a shipped build.
func NewHostLocator() cliprobe.Locator {
	if runtime.GOOS == "darwin" {
		return NewDarwinLocator()
	}
	return cliprobe.NewPathLocator("git")
}

// discoveryTTL bounds how long a resolved GitStatus is trusted before Status re-probes: long enough that app.init and a
// repo.open share one probe (--version is a real spawn), short enough that a git upgrade is seen in-session.
const discoveryTTL = 30 * time.Second

// Discovery locates a candidate, runs --version on it and classifies the result into GitStatus, cached per
// configuredPath for discoveryTTL via the Clock (a fake clock proves caching without a real sleep).
type Discovery struct {
	locator cliprobe.Locator
	runner  Runner
	cache   *cliprobe.Cache[GitStatus]
}

// NewDiscovery constructs a Discovery over Locator, Runner and Clock seams, each fakeable independently.
func NewDiscovery(locator cliprobe.Locator, runner Runner, clock cliprobe.Clock) *Discovery {
	return &Discovery{
		locator: locator, runner: runner,
		cache: cliprobe.NewCache(clock, func(GitStatus) time.Duration { return discoveryTTL }),
	}
}

// Status resolves and classifies git for configuredPath (the git.path setting's current value,
// "" meaning "use discovery"), reusing a cached result within discoveryTTL.
func (d *Discovery) Status(ctx context.Context, configuredPath string) GitStatus {
	return d.cache.Get(ctx, configuredPath, func(ctx context.Context) GitStatus { return d.probe(ctx, configuredPath) })
}

// versionProbeTimeout bounds the --version probe: a request ctx has no deadline, so a wedged binary (the Command Line
// Tools trap) would otherwise hang app.init.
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
