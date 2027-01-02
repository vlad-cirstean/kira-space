// Package agentsandbox is the test copy of the wire types of internal/agentsandbox.
package agentsandbox

type NetworkMode string

type Access string

type Policy struct {
	RunID      string
	Access     Access
	Write      []string
	RunDir     string
	Read       []string
	ReadGiven  []string
	Allow      []string
	DenyWrite  []string
	Network    NetworkMode
	Hosts      []string
	Harden     bool
	Git        []GitLayout
	GitCommon  []string
	GitProtect []string
	Scratch    string
	Cache      string
	ConfigDir  string
	ContextDir string
	ReadFiles  []string
	Ports      []int
}

type GitLayout struct {
	Worktree  string
	GitDir    string
	CommonDir string
}

const NotEnforcedKey = "backend.space.ade.sandbox.notEnforced.body"
const NotEnforcedScriptKey = "backend.space.ade.sandbox.notEnforcedScript.body"
const MaxDenials = 50
const NetworkOn NetworkMode = "on"
const NetworkOff NetworkMode = "off"
const NetworkAllowlist NetworkMode = "allowlist"
const MaxHosts = 64
const CoverageEnforced = "enforced"
const CoverageAdvisory = "advisory"
const AccessWrite Access = "write"
const AccessRead Access = "read"
const AccessOff Access = "off"
const GeneratorVersion = "kira-sbpl/1"
