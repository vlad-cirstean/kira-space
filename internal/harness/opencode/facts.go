package opencode

// Every constant and table below is a fact about the opencode CLI: "verified" means seen on 1.19.5,
// "UNVERIFIED Un" assumed (Un is the probe id).

// sessionIDPrefix: ids look like ses_e6561b1c7ffeXywFgamxk8TJGD (U1, verified).
const sessionIDPrefix = "ses_"

// interactiveNeedsPermission: the default permission allows every tool (U9, verified);
// external_directory still asks, AddDirs ride permission.
const interactiveNeedsPermission = false

// capsCost: no cost cap flag or config exists (U17, UNVERIFIED).
const capsCost = false

// resumeLostMarkers are lowercase error substrings of `-s <unknown id>` (U5, UNVERIFIED: the probe
// hung on stdin).
var resumeLostMarkers = []string{"session not found", "session does not exist", "no session found"}

// sessionEnv ties a child to an OpenCode session running this process (U13, partly verified).
var sessionEnv = []string{
	"OPENCODE", "OPENCODE_PID", "OPENCODE_CLIENT", "OPENCODE_TERMINAL", "OPENCODE_SERVER_PASSWORD",
	"OPENCODE_SERVER_USERNAME", "OPENCODE_WORKSPACE_ID", "OPENCODE_ROUTE", "OPENCODE_CALLER",
}

// layerEnv are the config layers a run loading no user config must not inherit (verified).
var layerEnv = []string{"OPENCODE_CONFIG", "OPENCODE_CONFIG_DIR", "OPENCODE_CONFIG_CONTENT", "OPENCODE_PERMISSION"}

// hookConfigDirEnv is the layer the hook plugin rides (Compose adds it after the command), so a
// hermetic launch never unsets it.
const hookConfigDirEnv = "OPENCODE_CONFIG_DIR"

// quietEnv is the environment of a run with the network off (U14).
var quietEnv = []string{"OPENCODE_DISABLE_AUTOUPDATE=1", "OPENCODE_DISABLE_LSP_DOWNLOAD=1"}

// apiSuffixes are the model API hosts a network-off run may reach (U16, UNVERIFIED).
var apiSuffixes = []string{
	"opencode.ai", "models.dev", "anthropic.com", "openai.com", "googleapis.com", "openrouter.ai",
	"githubcopilot.com", "x.ai", "groq.com", "mistral.ai", "deepseek.com",
}

// homeCandidates are install paths probed after PATH (U15, UNVERIFIED).
var homeCandidates = []string{".opencode/bin/opencode", ".local/bin/opencode", ".bun/bin/opencode"}

// systemCandidates are the system-wide install paths (U15, UNVERIFIED).
var systemCandidates = []string{"/usr/local/bin/opencode", "/opt/homebrew/bin/opencode"}

// builtinTools maps a Kira (Claude) tool name to the OpenCode permission ids it covers (U8
// verified; websearch UNVERIFIED).
var builtinTools = map[string][]string{
	"Read":         {"read"},
	"Glob":         {"glob"},
	"Grep":         {"grep"},
	"Edit":         {"edit"},
	"MultiEdit":    {"edit"},
	"NotebookEdit": {"edit"},
	"Write":        {"write"},
	"Bash":         {"bash"},
	"WebFetch":     {"webfetch"},
	"WebSearch":    {"websearch"},
	"TodoWrite":    {"todowrite"},
	"Task":         {"task"},
	"Skill":        {"skill"},
}

// builtinIDs are the built-in tool ids a run can turn off (verified, `debug agent build`).
var builtinIDs = []string{"bash", "read", "glob", "grep", "edit", "write", "task", "webfetch", "todowrite", "skill"}

// mcpToolKey is an MCP tool's permission key (U7, UNVERIFIED); a server's wildcard is `<server>_*`.
func mcpToolKey(server, tool string) string {
	if tool == "" {
		return server + "_*"
	}
	return server + "_" + tool
}

const instructionsKey = "instructions"

// Hooks load through OPENCODE_CONFIG_DIR/opencode.json (Q-OC2, verified).

// Resume re-reads the instructions file, so an edit before `run -s <id>` reaches the model (Q-OC4);
// no harness.ContextKeeper.

// {env:HOME} expands in the content text (Q-OC7), so a value holding a substitutionMarks entry is
// refused.
var substitutionMarks = []string{"{env:", "{file:"}

// maxConfigContent caps the OPENCODE_CONFIG_CONTENT document: Linux MAX_ARG_STRLEN is 128 KiB per
// environment string.
const maxConfigContent = 64 << 10

// User-level config (probed on 1.19.5; internal/agentport holds the file names, G5 keeps them out
// of here):
//   - in the user config dir opencode.json, opencode.jsonc and config.json all load;
//     opencode.jsonc wins
//     over opencode.json. Export edits the winner, import reads it.
//   - JSONC (comment, trailing comma) is accepted.
//   - {env:X} is substituted in the user config (an mcp url) and in a local server's `environment`
//     value, which reaches its process; an unset variable becomes the empty string.
//   - `permission` keeps edit, bash pattern maps and webfetch, in order.
//   - a run or `debug config` rewrites the user's opencode.json: inserts "$schema" first, keeps
//     the rest
//     minified, creates package.json, package-lock.json and node_modules in the config dir. Export
//     must tolerate a "$schema" insert between preview and apply.
//   - the global AGENTS.md in the user config dir reaches the model with or without `instructions`.
//     OPENCODE_CONFIG_DIR adds a layer: user opencode.json still loads, but global AGENTS.md is
//     read
//     from OPENCODE_CONFIG_DIR instead.
//   - an npm plugin name is accepted; import takes file:// plugins only.

// Hermetic launches:
//   - H-OC1: with XDG_CONFIG_HOME at a dir linking every ~/.config entry except `opencode`, `debug
//     config`
//     drops the user's `model`, `mcp` and `plugin`; a project opencode.json `mcp` stays.
//   - H-OC2: ~/.opencode/opencode.json still loads under the redirect. Only a HOME redirect drops
//     it,
//     and that moves git, ssh and tool config too: not done, a Known open item.
//   - H-OC3: under the redirect ~/.claude/skills, ~/.agents/skills, project .claude/skills and
//     project
//     .opencode/skill load; ~/.config/opencode/skill drops. OPENCODE_DISABLE_CLAUDE_CODE_SKILLS=1
//     drops
//     the .claude ones; OPENCODE_DISABLE_EXTERNAL_SKILLS=1 also drops ~/.agents/skills. No name
//     drops only
//     user skills, so none is set and the user-skill leak is a Known open item.
//   - H-OC4: baseline instructions are global AGENTS.md, project AGENTS.md and Kira's file;
//     ~/.claude/CLAUDE.md does not arrive (AGENTS.md wins). Redirect alone: it arrives once the
//     global
//     AGENTS.md is gone. Redirect plus OPENCODE_DISABLE_CLAUDE_CODE_PROMPT=1: only project
//     AGENTS.md and
//     Kira's file arrive, and a project CLAUDE.md drops too.
//   - H-OC5: the data dir (log/, snapshot/, repos/, opencode.db) holds auth and sessions; the
//     redirect
//     leaves it alone, login survives.
//
// hermeticEnv is the OPENCODE_DISABLE_* set of a hermetic launch that keeps project config.
var hermeticEnv = []string{"OPENCODE_DISABLE_CLAUDE_CODE_PROMPT=1"}
