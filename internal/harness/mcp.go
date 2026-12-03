package harness

import (
	"context"
	"encoding/json"
	"time"
)

// MCPCallTimeout is the longest wait any Kira MCP tool holds one call (a state call awaiting
// approval, or a query with run and result approval: two 10 min waits plus run and margin); it
// lifts the agent CLI's 60 s default through each server's timeout and MCP_TOOL_TIMEOUT.
const MCPCallTimeout = 35 * time.Minute

// MCPHost renders MCP wiring in the provider's formats and lists the user's own MCP servers.
type MCPHost interface {
	MCPConfig(servers []MCPServer) ([]byte, error)
	MCPToolName(t MCPTool) string
	ToolArgs(p ToolPolicy) (tools, allowed []string)
	// UserMCPServers lists the servers the agent's CLI reports for dir, without secrets.
	UserMCPServers(ctx context.Context, dir string) ([]UserServer, error)
	// UserMCPPresence is UserMCPServers for a presence check of the want names: reused longer while
	// it has them all; with wait false it never blocks (known false then).
	UserMCPPresence(ctx context.Context, dir string, want []string, wait bool) (servers []UserServer, known bool, err error)
	// MCPInstaller registers MCP servers with the agent's own CLI.
	MCPInstaller() MCPInstaller
}

type MCPServer struct {
	Name    string
	URL     string
	Headers map[string]string
	Command string
	Args    []string
	Env     map[string]string
	// Timeout caps one tool call; 0 leaves the agent's default.
	Timeout time.Duration
}

type MCPTool struct{ Server, Tool string }

// ToolPolicy is a smart script's tools in Kira's tool vocabulary (Claude's built-in names).
type ToolPolicy struct {
	Builtins     []string
	BashPatterns []string
	MCP          []MCPTools // user servers and their ticked tools
	Extra        []string   // already-rendered names appended last (Kira tools)
}

type MCPTools struct {
	Server string
	// AllTools grants every tool of the server; Tools is then empty.
	AllTools bool
	Tools    []string
}

func ToolNames(p MCPHost, ts ...MCPTool) []string {
	out := make([]string, 0, len(ts))
	for _, t := range ts {
		out = append(out, p.MCPToolName(t))
	}
	return out
}

// ToolLoader is a provider that lists MCP tools lazily: LoadHint makes the agent load exactly the
// given tools before its first call.
type ToolLoader interface {
	LoadHint(ts ...MCPTool) string
}

// UserServer is one MCP server from the user's agent config, without secrets.
type UserServer struct {
	Name      string `json:"name"`
	Transport string `json:"transport"`
	// Target is the command's base name or URL host, never args, env or headers.
	Target string `json:"target"`
	// Status is the agent's own health report: connected, failed, needsAuth, pending or unknown.
	Status string `json:"status"`
}

// ErrServerGone means a named server is not in the agent's MCP list; Agent is the provider's
// display label.
type ErrServerGone struct{ Name, Agent string }

func (e ErrServerGone) Error() string {
	return "MCP server " + e.Name + " is no longer in your " + e.Agent + " config"
}

// MCPInstaller registers MCP servers with the agent's CLI; Install never returns a Go error: an
// attempt is a value the pane renders.
type MCPInstaller interface {
	Status() InstallStatus
	Install(ctx context.Context, name, url, helperPath string) InstallResult
	// Command renders the copy-paste text of the install, never executed.
	Command(name, url, helperPath string) string
}

// JSONInstaller registers a server from the CLI's own JSON document, replacing a same-name
// registration; extraEnv joins the CLI's environment.
type JSONInstaller interface {
	InstallJSON(ctx context.Context, name string, server json.RawMessage, extraEnv []string) InstallResult
}

// InstallStatus is the pane's pre-click read; Install re-resolves everything itself.
type InstallStatus struct {
	// Path is "" when the CLI was found at no probed location.
	Path string
	// Probed lists every path considered, in probe order.
	Probed []string
}

type InstallResult struct {
	Outcome string
	// Detail is a bounded single-line reason on OutcomeInstallFailed, never a token.
	Detail string
	Probed []string
}

const (
	// OutcomeInstalled: the CLI was found and registered the server.
	OutcomeInstalled = "installed"
	// OutcomeNotFound: no CLI at any probed location; not a failure, the command is on screen to
	// copy.
	OutcomeNotFound = "notFound"
	// OutcomeInstallFailed: the CLI was found but exited non-zero or could not be spawned.
	OutcomeInstallFailed = "installFailed"
)

// ActiveInstaller resolves the active provider's installer on every call, so a provider switch
// applies to the next click.
func ActiveInstaller(sel Selector) MCPInstaller { return activeInstaller{sel} }

type activeInstaller struct{ sel Selector }

func (a activeInstaller) inst() MCPInstaller { return a.sel.Active().MCPInstaller() }

func (a activeInstaller) Status() InstallStatus { return a.inst().Status() }

func (a activeInstaller) Install(ctx context.Context, name, url, helperPath string) InstallResult {
	return a.inst().Install(ctx, name, url, helperPath)
}

func (a activeInstaller) Command(name, url, helperPath string) string {
	return a.inst().Command(name, url, helperPath)
}
