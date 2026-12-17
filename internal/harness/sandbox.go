package harness

import "path/filepath"

type Sandboxed interface {
	// SandboxNeeds is what the agent itself needs inside a confined run. bin is the resolved CLI
	// path, "" when it was not found.
	SandboxNeeds(home, bin string) SandboxNeeds
	// SandboxDenies are tool denials that back the profile (the only layer off macOS).
	SandboxDenies(readOnly bool, readDirs []string, network bool) []string
	// APIHosts is the network allowlist of a run with the network off: exact hosts and domain
	// suffixes (each also matches its subdomains).
	APIHosts(getenv func(string) string) (exact, suffixes []string)
}

// SandboxNeeds are absolute paths unless noted.
type SandboxNeeds struct {
	// InstallPrefix is the read-only install tree of the CLI.
	InstallPrefix string
	// ConfigDirs are home config dirs the agent reads and writes; user paths may not cover them.
	ConfigDirs []string
	// ConfigFiles are home config file prefixes the agent reads and writes (regex prefix match).
	ConfigFiles []string
	// ProtectFiles are config files never written, relative to ConfigDirs[0].
	ProtectFiles []string
	// ProtectDirs are config dirs never written (hooks run unsandboxed), relative to ConfigDirs[0].
	ProtectDirs []string
	QuietEnv    []string
}

// SandboxDenies are the tool denials both providers return, in Kira's vocabulary (Claude's tool
// names): all edits when readOnly, else edits under readDirs; ref-changing git commands; the web
// tools when network is off.
func SandboxDenies(readOnly bool, readDirs []string, network bool) []string {
	var out []string
	if readOnly {
		out = append(out, "Edit", "Write", "NotebookEdit")
	} else {
		for _, r := range readDirs {
			out = append(out, "Edit(/"+filepath.ToSlash(r)+"/**)")
		}
	}
	out = append(out, gitDenies("branch", "worktree", "checkout -b", "switch -c", "push", "fetch", "tag", "stash")...)
	if !network {
		out = append(out, "WebFetch", "WebSearch")
	}
	return out
}

// gitDenies spells each git subcommand prefix as a Bash deny rule.
func gitDenies(subs ...string) []string {
	out := make([]string, len(subs))
	for i, sub := range subs {
		out[i] = "Bash(git " + sub + ":*)"
	}
	return out
}

// InstallPrefix is the CLI's read-only install tree: the binary's folder, or its parent when that
// folder is bin (npm-style install). bin is resolved; "" gives "".
func InstallPrefix(bin string) string {
	if bin == "" {
		return ""
	}
	dir := filepath.Dir(bin)
	if filepath.Base(dir) == "bin" {
		return filepath.Dir(dir)
	}
	return dir
}
