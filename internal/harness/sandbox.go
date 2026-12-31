package harness

import (
	"path/filepath"

	"github.com/kirathecat/kira-studio/internal/fileservice"
)

type Sandboxed interface {
	// SandboxNeeds is what the agent itself needs inside a confined run. bin is the resolved CLI
	// path, "" when it was not found.
	SandboxNeeds(home, bin string) SandboxNeeds
	// SandboxDenies are tool denials that back the profile (the only layer off macOS).
	SandboxDenies(in SandboxDenyInput) []string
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

// SandboxDenyInput is what the tool denials depend on.
type SandboxDenyInput struct {
	// ReadOnly denies every edit; else edits under Read are denied.
	ReadOnly bool
	Read     []string
	// NetworkOn is false when the owner closed the open web: the web tools are denied.
	NetworkOn bool
	// Harden denies reading the credential stores under Home.
	Harden bool
	Home   string
}

// HardenReadDirs and HardenReadFiles are the credential stores a hardened run never reads: the
// profile denies them on macOS, the tool denials ask for it elsewhere.
func HardenReadDirs(home string) []string {
	return []string{
		filepath.Join(home, ".ssh"), filepath.Join(home, ".aws"), filepath.Join(home, ".config", "gcloud"), filepath.Join(home, ".kube"),
	}
}

func HardenReadFiles(home string) []string {
	return []string{
		filepath.Join(home, ".docker", "config.json"), filepath.Join(home, ".cargo", "credentials"),
		filepath.Join(home, ".cargo", "credentials.toml"), filepath.Join(home, ".config", "git", "credentials"),
	}
}

// SandboxDenies are the tool denials both providers return, in Kira's vocabulary (Claude's tool
// names): all edits when ReadOnly, else edits under Read; the web tools when the network is off;
// the credential stores' reads when hardened.
func SandboxDenies(in SandboxDenyInput) []string {
	var out []string
	if in.ReadOnly {
		out = append(out, "Edit", "Write", "NotebookEdit")
	} else {
		for _, r := range in.Read {
			out = append(out, "Edit(/"+filepath.ToSlash(r)+"/**)")
		}
	}
	if !in.NetworkOn {
		out = append(out, "WebFetch", "WebSearch")
	}
	if in.Harden && in.Home != "" {
		for _, dir := range HardenReadDirs(in.Home) {
			for _, d := range fileservice.Spellings(dir) {
				out = append(out, "Read(/"+filepath.ToSlash(d)+"/**)")
			}
		}
		for _, file := range HardenReadFiles(in.Home) {
			for _, f := range fileservice.Spellings(file) {
				out = append(out, "Read(/"+filepath.ToSlash(f)+")")
			}
		}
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
