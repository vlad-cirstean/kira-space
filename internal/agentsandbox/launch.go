package agentsandbox

import (
	"path/filepath"
	"slices"

	"github.com/kirathecat/kira-studio/internal/harness"
)

// Flags are the permission flags backing the profile everywhere, the only layer on Linux; the CLI
// refuses early.
func Flags(p Policy, rt Runtime) (addDirs, disallowed []string) {
	agent := rt.Provider
	addDirs = appendUnique(addDirs, p.Read...)
	addDirs = appendUnique(addDirs, p.Allow...)
	addDirs = appendUnique(addDirs, p.Scratch)
	if agent != nil {
		// A read run must edit its allowed task folder, but a blanket tool deny beats --add-dir, so
		// it denies only the read folders.
		disallowed = agent.SandboxDenies(harness.SandboxDenyInput{
			ReadOnly: p.Access == AccessRead && len(p.Allow) == 0, Read: append(slices.Clone(p.Read), p.ReadGiven...), NetworkOn: p.Network != NetworkOff,
			Harden: p.Harden, Home: rt.Home,
		})
	}
	return addDirs, disallowed
}

// Env is the sandboxed run's environment overrides. proxyURL is set when the network is not on.
func Env(p Policy, rt Runtime, proxyURL string) []string {
	cache := func(name string) string { return filepath.Join(p.Cache, name) }
	env := []string{
		"TMPDIR=" + filepath.Join(p.Scratch, "tmp"),
		"XDG_CACHE_HOME=" + cache("xdg"),
		"GOCACHE=" + cache("go-build"),
		"GOMODCACHE=" + cache("gomod"),
		"GOFLAGS=-modcacherw",
		"npm_config_cache=" + cache("npm"),
		"BUN_INSTALL_CACHE_DIR=" + cache("bun"),
		"PIP_CACHE_DIR=" + cache("pip"),
		"YARN_CACHE_FOLDER=" + cache("yarn"),
		"GIT_CONFIG_COUNT=2",
		"GIT_CONFIG_KEY_0=gc.auto", "GIT_CONFIG_VALUE_0=0",
		"GIT_CONFIG_KEY_1=maintenance.auto", "GIT_CONFIG_VALUE_1=false",
	}
	if p.Access == AccessRead {
		env = append(env, "GIT_OPTIONAL_LOCKS=0")
	}
	for _, k := range HardenUnset(p) {
		env = append(env, k+"=")
	}
	if proxyURL != "" {
		env = append(env, "HTTPS_PROXY="+proxyURL, "HTTP_PROXY="+proxyURL, "https_proxy="+proxyURL, "http_proxy="+proxyURL,
			"NO_PROXY=localhost,127.0.0.1,::1")
		env = append(env, rt.Agent.QuietEnv...)
	}
	return env
}

// HardenUnset names the environment a hardened run loses: the SSH agent socket.
func HardenUnset(p Policy) []string {
	if !p.Harden {
		return nil
	}
	return []string{"SSH_AUTH_SOCK"}
}
