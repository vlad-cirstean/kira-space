package claude

import (
	"cmp"
	"net/url"
	"path/filepath"
	"strings"

	"github.com/kirathecat/kira-studio/internal/harness"
)

var (
	configFiles   = []string{"settings.json", "settings.local.json", "CLAUDE.md", "keybindings.json"}
	extensionDirs = []string{"commands", "agents", "skills", "plugins", "hooks", "output-styles"}
)

// SandboxNeeds: install tree is two levels above bin/claude (npm-style) else the binary's folder;
// ~/.claude hooks run unsandboxed, so its dirs are protected.
func (*Provider) SandboxNeeds(home, bin string) harness.SandboxNeeds {
	n := harness.SandboxNeeds{QuietEnv: []string{
		"DISABLE_TELEMETRY=1", "DISABLE_ERROR_REPORTING=1", "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1",
	}}
	n.InstallPrefix = harness.InstallPrefix(bin)
	if home == "" {
		return n
	}
	n.ConfigDirs = []string{filepath.Join(home, ".claude")}
	n.ConfigFiles = []string{filepath.Join(home, ".claude.json")}
	n.ProtectFiles = configFiles
	n.ProtectDirs = extensionDirs
	return n
}

// SandboxDenies is Kira's shared denials.
func (*Provider) SandboxDenies(readOnly bool, readDirs []string, network bool) []string {
	return harness.SandboxDenies(readOnly, readDirs, network)
}

// APIHosts is anthropic.com, claude.ai and claude.com with subdomains, the base-URL variables'
// hosts, and the cloud providers' exact runtime and auth hosts of the configured region when the
// matching CLAUDE_CODE_USE_* switch is on. A whole cloud suffix would let a network-off run reach
// any bucket or API of the account.
func (*Provider) APIHosts(getenv func(string) string) (exact, suffixes []string) {
	for _, k := range []string{"ANTHROPIC_BASE_URL", "ANTHROPIC_BEDROCK_BASE_URL", "ANTHROPIC_VERTEX_BASE_URL"} {
		if u, err := url.Parse(getenv(k)); err == nil && u.Hostname() != "" {
			exact = append(exact, strings.ToLower(u.Hostname()))
		}
	}
	suffixes = []string{"anthropic.com", "claude.ai", "claude.com"}
	if getenv("CLAUDE_CODE_USE_BEDROCK") == "1" {
		if r := cmp.Or(getenv("AWS_REGION"), getenv("AWS_DEFAULT_REGION")); isRegion(r) {
			exact = append(exact, "bedrock-runtime."+r+".amazonaws.com", "bedrock."+r+".amazonaws.com", "sts."+r+".amazonaws.com")
		}
	}
	if getenv("CLAUDE_CODE_USE_VERTEX") == "1" {
		exact = append(exact, "aiplatform.googleapis.com", "oauth2.googleapis.com")
		if r := getenv("CLOUD_ML_REGION"); isRegion(r) && r != "global" {
			exact = append(exact, r+"-aiplatform.googleapis.com")
		}
	}
	return exact, suffixes
}

// isRegion keeps a malformed variable from shaping a host name.
func isRegion(r string) bool {
	if r == "" {
		return false
	}
	for _, c := range r {
		if (c < 'a' || c > 'z') && (c < '0' || c > '9') && c != '-' {
			return false
		}
	}
	return true
}
