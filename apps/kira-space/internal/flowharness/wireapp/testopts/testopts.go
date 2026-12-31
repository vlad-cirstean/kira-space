// Package testopts is the options document a test build of the backend reads from
// KIRA_TEST_OPTIONS. Durations are whole milliseconds (suffix Ms, 0 means no wait, absent means
// the app's own), times are RFC 3339 in UTC, paths are absolute.
package testopts

import "time"

// Version is the document version this package writes.
const Version = 1

const (
	SecretsInsecure    = "insecure"
	SecretsUnavailable = "unavailable"

	UserEnvProcess = "process"
	UserEnvLogin   = "login"

	Loopback = "loopback"
	Stub     = "stub"

	// SandboxFake is the test sandbox enforcer.
	SandboxFake = "fake"

	GitHubOnPath = "path"
	Absent       = "absent"
	// Host marks a seam whose fake lives in the test process, asked over the host lane.
	Host = "host"

	ProviderFake = "fake"
	ProviderLean = "lean"
)

type Document struct {
	Version        int            `json:"version"`
	Secrets        string         `json:"secrets"`
	UserEnv        string         `json:"userEnv"`
	Phone          Phone          `json:"phone"`
	Clocks         Clocks         `json:"clocks"`
	Limits         Limits         `json:"limits"`
	DbMcp          DbMcp          `json:"dbMcp"`
	Sandbox        Sandbox        `json:"sandbox"`
	CodeHosts      CodeHosts      `json:"codeHosts"`
	ChangeRequests ChangeRequests `json:"changeRequests"`
	Docker         Docker         `json:"docker"`
	Agents         Agents         `json:"agents"`
	Runner         Runner         `json:"runner"`
	Update         Update         `json:"update"`
	Wayland        bool           `json:"wayland"`
	HostSeams      HostSeams      `json:"hostSeams"`
}

type Phone struct {
	Network string `json:"network"`
	Assets  string `json:"assets"`
}

// Clocks are the start times of the app's injectable clocks.
type Clocks struct {
	SchedulerStart *time.Time `json:"schedulerStart,omitempty"`
	TasksStart     *time.Time `json:"tasksStart,omitempty"`
	PhoneStart     *time.Time `json:"phoneStart,omitempty"`
}

type Limits struct {
	TrackerGraceMs         *int64 `json:"trackerGraceMs,omitempty"`
	SessionRestoreWindowMs *int64 `json:"sessionRestoreWindowMs,omitempty"`
	TaskRequestWaitMs      *int64 `json:"taskRequestWaitMs,omitempty"`
	SmartTimeoutMs         *int64 `json:"smartTimeoutMs,omitempty"`
	ScheduleTimeoutMs      *int64 `json:"scheduleTimeoutMs,omitempty"`
}

type DbMcp struct {
	// Port 0 takes a free one; a restart keeps it.
	Port               int      `json:"port"`
	ApprovalTimeoutMs  *int64   `json:"approvalTimeoutMs,omitempty"`
	HeldPerResultBytes *int     `json:"heldPerResultBytes,omitempty"`
	HeldTotalBytes     *int     `json:"heldTotalBytes,omitempty"`
	ExtraLimits        []string `json:"extraLimits,omitempty"` // of rows, time, browse, big
}

type Sandbox struct {
	Mode     string `json:"mode"`
	Dir      string `json:"dir"`
	Enforced bool   `json:"enforced"`
}

type CodeHosts struct {
	GitHub string   `json:"github"` // GitHubOnPath or Absent
	Azure  string   `json:"azure"`  // Absent or Host
	Extra  []string `json:"extra,omitempty"`
}

type ChangeRequests struct {
	Sync  CRSync `json:"sync"`
	Watch bool   `json:"watch"`
}

type CRSync struct {
	Enabled          bool  `json:"enabled"`
	MinGapMs         int64 `json:"minGapMs"`
	ChecksIntervalMs int64 `json:"checksIntervalMs"`
	BackoffInitialMs int64 `json:"backoffInitialMs"`
	BackoffMaxMs     int64 `json:"backoffMaxMs"`
}

type Docker struct {
	Restore   *DockerRestore `json:"restore,omitempty"`
	BootProbe string         `json:"bootProbe"` // Absent or Host
}

type DockerRestore struct {
	TickMs       int64 `json:"tickMs"`
	GraceMs      int64 `json:"graceMs"`
	PolicyWaitMs int64 `json:"policyWaitMs"`
}

type Agents struct {
	Providers []string `json:"providers,omitempty"` // of ProviderFake, ProviderLean
}

type Runner struct {
	Source  string   `json:"source,omitempty"`
	Home    string   `json:"home,omitempty"`
	Version string   `json:"version,omitempty"`
	StandIn *StandIn `json:"standIn,omitempty"`
}

// StandIn is the runner daemon that plays a Docker host.
type StandIn struct {
	State string `json:"state"`
	Work  string `json:"work"`
}

type Update struct {
	Running string `json:"running,omitempty"`
	Server  string `json:"server,omitempty"`
}

// HostSeams says which app seams answer through the host lane.
type HostSeams struct {
	Editor         bool `json:"editor"`
	ImageClipboard bool `json:"imageClipboard"`
	KeepAwake      bool `json:"keepAwake"`
	OSAuth         bool `json:"osAuth"`
	McpInstaller   bool `json:"mcpInstaller"`
	FileHandlers   bool `json:"fileHandlers"`
	WindowFocus    bool `json:"windowFocus"`
}

// Default is what a flow test runs with when it asks for nothing else. Sandbox.Dir is the
// writer's to fill.
func Default() Document {
	return Document{
		Version: Version, Secrets: SecretsInsecure, UserEnv: UserEnvProcess,
		Phone:     Phone{Network: Loopback, Assets: Stub},
		Sandbox:   Sandbox{Mode: SandboxFake},
		CodeHosts: CodeHosts{GitHub: GitHubOnPath, Azure: Absent},
		ChangeRequests: ChangeRequests{
			Sync: CRSync{BackoffInitialMs: 20, BackoffMaxMs: 100},
		},
		Docker:    Docker{BootProbe: Absent},
		HostSeams: HostSeams{Editor: true, ImageClipboard: true, KeepAwake: true, OSAuth: true, McpInstaller: true},
	}
}
