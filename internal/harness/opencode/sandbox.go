package opencode

import (
	"path/filepath"

	"github.com/kirathecat/kira-studio/internal/harness"
)

// Names OpenCode's home dirs and config files as sandbox paths; Kira never opens them.

// homeConfigDirs are the home dirs OpenCode reads and writes, config first (V4, verified).
var homeConfigDirs = []string{".config/opencode", ".local/share/opencode", ".local/state/opencode", ".cache/opencode"}

// protectFiles and protectDirs are config entries that run code or hold instructions, so a
// sandboxed run never writes them (plugin dirs UNVERIFIED, U12).
var (
	protectFiles = []string{"opencode.json", "opencode.jsonc", "AGENTS.md"}
	protectDirs  = []string{"plugin", "plugins", "agent", "command", "mode"}
)

// SandboxNeeds treats the install tree as two levels above bin/opencode for an npm-style install (a
// symlink into the package), else the binary's folder.
func (*Provider) SandboxNeeds(home, bin string) harness.SandboxNeeds {
	n := harness.SandboxNeeds{QuietEnv: quietEnv}
	n.InstallPrefix = harness.InstallPrefix(bin)
	if home == "" {
		return n
	}
	for _, d := range homeConfigDirs {
		n.ConfigDirs = append(n.ConfigDirs, filepath.Join(home, filepath.FromSlash(d)))
	}
	n.ProtectFiles = protectFiles
	n.ProtectDirs = protectDirs
	return n
}

// SandboxDenies returns tool denials in Kira's (Claude's) names for RunHeadless to translate.
func (*Provider) SandboxDenies(readOnly bool, readDirs []string, network bool) []string {
	return harness.SandboxDenies(readOnly, readDirs, network)
}

// APIHosts: the model API suffixes only (U16); the base-URL variables of each provider are unknown.
func (*Provider) APIHosts(func(string) string) (exact, suffixes []string) {
	return nil, apiSuffixes
}
