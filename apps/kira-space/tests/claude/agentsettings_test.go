package claude

import ()

// agentSettingsProbe is the settings of TestAgentSettingsClaude: a secret reaches a hook, the stdio
// MCP server and the agent env.
type agentSettingsProbe struct {
	secret, hookOut, mcpOut string
}
