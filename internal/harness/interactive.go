package harness

type Launch struct {
	Command string
	// Env is KEY=value entries the agent process gets; never sent over the bridge.
	Env []string
	// SessionID is the id the agent runs under, "" when only known after launch.
	SessionID string
	// ConfigFile is the Kira-written provider config file a hook listener extends in place; "" =
	// none.
	ConfigFile string
	// AddDirs are the dirs the provider's hook listener grants through the settings it composes,
	// not through the command.
	AddDirs []string
}

type Interactive interface {
	InteractiveCommand(s InteractiveSpec) Launch
	WithPrompt(command, prompt string) string
}

type InteractiveSpec struct {
	Bin string
	// SessionID is the proposed id of a new session and the required id of a resume.
	SessionID string
	// Resume continues SessionID instead of starting it.
	Resume  bool
	AddDirs []string
	// MCPConfig is the path of a file holding MCPHost.MCPConfig's document; the provider passes it
	// as a flag or env.
	MCPConfig    string
	AllowedTools []string
	// ContextFile is the absolute path of the app's agent context (Markdown) for this launch; "" =
	// none.
	ContextFile string
	// BriefFile is the absolute path of the session's brief, for a BriefFiler; "" = none.
	BriefFile string
	// App is the app's agent settings rendered for this launch; nil = none. Only the provider maps
	// it.
	App *AppConfig
	// Hermetic loads none of the user's own agent config; only the provider maps it.
	Hermetic bool
	// IsolationDir is a Kira-owned 0700 dir an Isolator prepared for this launch; "" none.
	IsolationDir    string
	Sandbox         *SandboxExec
	DisallowedTools []string
	// Model and Effort choose the session's model and effort level; "" leaves the provider default.
	Model, Effort string
}
