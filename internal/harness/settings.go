package harness

import "encoding/json"

type SettingsHost interface {
	// SettingsSchema is the provider's settings.yaml section as JSON Schema (2020-12); no $ref or
	// $defs, as it is embedded under the provider's id.
	SettingsSchema() []byte
	// RenderSettings renders s natively for one launch kind. It writes nothing.
	RenderSettings(s AgentSettings, kind LaunchKind) (NativeConfig, error)
	KiraAdds() []string
}

type LaunchKind int

const (
	// LaunchInteractive is a TUI session.
	LaunchInteractive LaunchKind = iota
	// LaunchHeadless is an unattended run.
	LaunchHeadless
)

type AgentSettings struct {
	// Env values are resolved, or verbatim references for the settings view.
	Env map[string]string
	MCP []MCPServer
	// Allow and Deny are tool permissions in Kira's tool vocabulary.
	Allow, Deny []string
	// Hooks are the common hooks minus the provider's skipped ones.
	Hooks   []Hook
	Section json.RawMessage
	// Hermetic is set when the launch skips the user's own agent config; the provider adds what the
	// settings file alone can carry.
	Hermetic bool `json:"-"`
	// Reminder is text a provider re-injects after context compaction; Kira-owned, "" for none.
	Reminder string `json:"-"`
}

// Hook is one user hook command; Kira's own hooks are never in this list.
type Hook struct {
	Name, Matcher, Command string
	Event                  EventKind
	TimeoutSec             int
}

// NativeConfig is what a provider receives for one launch, before Kira writes any file.
type NativeConfig struct {
	Files []NativeFile
	// Env is KEY=value; it may carry secrets.
	Env []string
	// Notes are settings that are not applied, for the settings view.
	Notes []string
}

// NativeFile is one provider document keyed by Role; Inline means the bytes go through the
// environment, so Kira writes no file.
type NativeFile struct {
	Role, Name string
	Data       []byte
	Inline     bool
}

// AppConfig is NativeConfig after Kira wrote its files (0600); Env and Inline may carry secrets, so
// never return or log them.
type AppConfig struct {
	Files map[string]string
	// Inline maps a role to its bytes.
	Inline map[string][]byte
	Env    []string
}

func SettingsHostOf(p Provider) (SettingsHost, bool) {
	h, ok := p.(SettingsHost)
	return h, ok
}
