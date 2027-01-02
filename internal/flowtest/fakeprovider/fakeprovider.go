// Package fakeprovider names the fake agent providers of a test run: their ids, what a lean
// launch carries and the record of a headless run.
package fakeprovider

import "github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"

const (
	ID     = "fake"
	LeanID = "fake-lean"
)

// LeanEnv is the env entry every lean launch carries; the persona records it.
const LeanEnv = fakeagent.EnvPersonaConfig + "=lean-config"

type HeadlessCall struct {
	Model, Prompt, SessionID, Resume string
	Context                          []byte
	// App is the bytes of the app settings file the run was given and AppEnv its env; nil when
	// none.
	App    []byte
	AppEnv []string
	// Hermetic is the spec's flag; Isolated its isolation; MCPConfigs the config files it named.
	Hermetic, Isolated bool
	MCPConfigs         []string
	UserMCP            []string
}
