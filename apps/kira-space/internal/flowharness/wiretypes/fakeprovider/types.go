// Package fakeprovider is the test copy of the wire types of internal/flowtest/fakeprovider.
package fakeprovider

type HeadlessCall struct {
	Model      string
	Prompt     string
	SessionID  string
	Resume     string
	Context    []byte
	App        []byte
	AppEnv     []string
	Hermetic   bool
	Isolated   bool
	MCPConfigs []string
	UserMCP    []string
}

const ID = "fake"
const LeanID = "fake-lean"
const LeanEnv = "KIRA_FAKE_CONFIG=lean-config"
