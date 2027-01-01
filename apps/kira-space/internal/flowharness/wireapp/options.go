package wireapp

import (
	"context"
	"encoding/json"
	"path/filepath"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp/fakehandlers"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp/fakehost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp/testopts"
)

// HostHandler answers one host call of the backend.
type HostHandler func(ctx context.Context, args json.RawMessage) (any, error)

type settings struct {
	home    rig.HomeOptions
	doc     testopts.Document
	runner  bool
	hosts   bool
	handles map[string]HostHandler
	fakes   fakes

	env          map[string]string
	editDocument func([]byte) []byte
	prepare      []func(*rig.Dirs)
}

// fakes are the ones a test hands to New.
type fakes struct {
	handlersDB fakehandlers.Registry
	az         AzCLI
	codeHosts  map[string]fakehost.Provider
	boots      BootProbe
}

// Opt tweaks New.
type Opt func(*settings)

// WithOptions edits the options document directly, for what no With function covers.
func WithOptions(edit func(*testopts.Document)) Opt { return func(s *settings) { edit(&s.doc) } }

// WithHost registers a handler for one host call before the backend starts.
func WithHost(method string, h HostHandler) Opt { return func(s *settings) { s.handles[method] = h } }

// WithEnv sets a variable of every backend start, over the harness's own.
func WithEnv(name, value string) Opt { return func(s *settings) { s.env[name] = value } }

// WithDocumentBytes edits the options document as written, for one the backend has to refuse.
func WithDocumentBytes(edit func([]byte) []byte) Opt {
	return func(s *settings) { s.editDocument = edit }
}

// WithPreparedHome runs prepare on the new home's folders before the first start.
func WithPreparedHome(prepare func(*rig.Dirs)) Opt {
	return func(s *settings) { s.prepare = append(s.prepare, prepare) }
}

// WithGitGate puts a git wrapper first on PATH; see rig.HomeOptions.GitGate.
func WithGitGate(dir string) Opt { return func(s *settings) { s.home.GitGate = dir } }

// WithFakeDocker links the test binary as `docker`, answered by the scenario's Docker rules.
func WithFakeDocker() Opt { return func(s *settings) { s.home.FakeDocker = true } }

// WithoutGh leaves gh off PATH entirely, system installs included.
func WithoutGh() Opt {
	return func(s *settings) { s.home.NoGh, s.doc.CodeHosts.GitHub = true, testopts.Absent }
}

// WithOpenCode puts the fake opencode on PATH.
func WithOpenCode() Opt { return func(s *settings) { s.home.OpenCode = true } }

// WithoutSecretStore boots with an unavailable cipher.
func WithoutSecretStore() Opt {
	return func(s *settings) { s.doc.Secrets = testopts.SecretsUnavailable }
}

// WithLoginShell makes children that run user code see the login shell's environment; set SHELL
// to a fake with App.Setenv or t.Setenv before New.
func WithLoginShell() Opt { return func(s *settings) { s.doc.UserEnv = testopts.UserEnvLogin } }

func ms(d time.Duration) *int64 {
	n := d.Milliseconds()
	return &n
}

// WithSessionRestoreWindow shortens how long after boot the restore dialog may open itself.
func WithSessionRestoreWindow(d time.Duration) Opt {
	return func(s *settings) { s.doc.Limits.SessionRestoreWindowMs = ms(d) }
}

// WithTrackerGrace shortens the tracker's grace window after a TUI spawn.
func WithTrackerGrace(d time.Duration) Opt {
	return func(s *settings) { s.doc.Limits.TrackerGraceMs = ms(d) }
}

func WithSmartTimeout(d time.Duration) Opt {
	return func(s *settings) { s.doc.Limits.SmartTimeoutMs = ms(d) }
}

// WithScheduleTimeout replaces every headless scheduled run's timeout.
func WithScheduleTimeout(d time.Duration) Opt {
	return func(s *settings) { s.doc.Limits.ScheduleTimeoutMs = ms(d) }
}

// WithTaskRequestWait bounds how long create_task waits for the user.
func WithTaskRequestWait(d time.Duration) Opt {
	return func(s *settings) { s.doc.Limits.TaskRequestWaitMs = ms(d) }
}

// WithNotifyCooldown replaces how long a terminal stays quiet after an agent notification.
func WithNotifyCooldown(d time.Duration) Opt {
	return func(s *settings) { s.doc.Limits.NotifyCooldownMs = ms(d) }
}

// WithMCPListTTL replaces how long a provider's MCP server list is cached.
func WithMCPListTTL(d time.Duration) Opt {
	return func(s *settings) { s.doc.Limits.McpListTTLMs = ms(d) }
}

// WithClaudeSystemPaths names where claude is installed outside PATH.
func WithClaudeSystemPaths(paths ...string) Opt {
	return func(s *settings) { s.doc.Agents.ClaudeSystemPaths = paths }
}

// WithApprovalTimeout replaces how long a DB MCP approval waits.
func WithApprovalTimeout(d time.Duration) Opt {
	return func(s *settings) { s.doc.DbMcp.ApprovalTimeoutMs = ms(d) }
}

// WithApprovalHeldCaps replaces the DB MCP held result caps, in bytes.
func WithApprovalHeldCaps(perResult, total int) Opt {
	return func(s *settings) {
		s.doc.DbMcp.HeldPerResultBytes, s.doc.DbMcp.HeldTotalBytes = &perResult, &total
	}
}

// WithDbMcpLimits adds run_query limits (rows, time, browse, big) no real engine trips
// deterministically.
func WithDbMcpLimits(names ...string) Opt {
	return func(s *settings) { s.doc.DbMcp.ExtraLimits = append(s.doc.DbMcp.ExtraLimits, names...) }
}

// WithWayland makes the capture hotkey report a Wayland session.
func WithWayland() Opt { return func(s *settings) { s.doc.Wayland = true } }

// WithWindowFocus replaces the window registry's focus state and raise with the test's.
func WithWindowFocus() Opt { return func(s *settings) { s.doc.HostSeams.WindowFocus = true } }

// WithFileHandlers swaps the default-app seam for h; without it default apps are unsupported.
func WithFileHandlers(h fakehandlers.Registry) Opt {
	return func(s *settings) { s.doc.HostSeams.FileHandlers, s.fakes.handlersDB = true, h }
}

// WithChangeRequestSync replaces the manual default sync config.
func WithChangeRequestSync(c testopts.CRSync) Opt {
	return func(s *settings) { s.doc.ChangeRequests.Sync = c }
}

// WithDockerOptions sets the Docker options; a probe answers the boot probe.
func WithDockerOptions(d testopts.Docker, probe ...BootProbe) Opt {
	return func(s *settings) {
		if len(probe) > 0 {
			d.BootProbe, s.fakes.boots = testopts.Host, probe[0]
		}
		if d.BootProbe == "" {
			d.BootProbe = testopts.Absent
		}
		s.doc.Docker = d
	}
}

// WithSandbox swaps the sandbox enforcer for another test one; an empty Dir keeps the harness's.
func WithSandbox(b testopts.Sandbox) Opt {
	return func(s *settings) {
		if b.Dir == "" {
			b.Dir = s.doc.Sandbox.Dir
		}
		s.doc.Sandbox = b
	}
}

// WithClock starts the scheduler's clock at start.
func WithClock(start time.Time) Opt {
	return func(s *settings) { s.doc.Clocks.SchedulerStart = utc(start) }
}

// WithTaskClock starts the task board's clock at start.
func WithTaskClock(start time.Time) Opt {
	return func(s *settings) { s.doc.Clocks.TasksStart = utc(start) }
}

// WithMobileClock starts the phone server's clock at start.
func WithMobileClock(start time.Time) Opt {
	return func(s *settings) { s.doc.Clocks.PhoneStart = utc(start) }
}

func utc(t time.Time) *time.Time {
	u := t.UTC()
	return &u
}

// WithProvider registers test-only agent providers (testopts.ProviderFake, ProviderLean) next to
// claude, in order.
func WithProvider(names ...string) Opt {
	return func(s *settings) { s.doc.Agents.Providers = names }
}

// WithAzure answers the Azure Repos provider's az seams with az; without it no az is found.
func WithAzure(az AzCLI) Opt {
	return func(s *settings) { s.doc.CodeHosts.Azure, s.fakes.az = testopts.Host, az }
}

// WithGitHost registers an extra code-host provider after GitHub and Azure Repos.
func WithGitHost(h fakehost.Provider) Opt {
	return func(s *settings) {
		s.doc.CodeHosts.Extra = append(s.doc.CodeHosts.Extra, h.ID())
		if s.fakes.codeHosts == nil {
			s.fakes.codeHosts = map[string]fakehost.Provider{}
		}
		s.fakes.codeHosts[h.ID()] = h
	}
}

// WithRunner runs agent terminals on a real kira-runner daemon. The daemon outlives Restart and
// Quit; the test's end kills it.
func WithRunner() Opt { return func(s *settings) { s.runner = true } }

// WithHosts is WithRunner plus a stand-in daemon that plays a Docker host.
func WithHosts() Opt { return func(s *settings) { s.runner, s.hosts = true, true } }

// WithUpdateChecker replaces the app update checker: the version running and the URL of the
// release index.
func WithUpdateChecker(running, server string) Opt {
	return func(s *settings) { s.doc.Update = testopts.Update{Running: running, Server: server} }
}

// runnerVersion names the flow app's daemon dir under <Root>/runner.
const runnerVersion = "flow"

func (s *settings) fill(t interface{ Helper() }, d *rig.Dirs, runnerBin string) {
	t.Helper()
	if s.doc.Sandbox.Dir == "" {
		s.doc.Sandbox.Dir = filepath.Join(d.Root, "sandbox")
	}
	if s.runner {
		s.doc.Runner.Source = runnerBin
		s.doc.Runner.Home = filepath.Join(d.Root, "runner")
		s.doc.Runner.Version = runnerVersion
	}
	if s.hosts {
		s.doc.Runner.StandIn = &testopts.StandIn{
			State: filepath.Join(d.Root, "host-runner"), Work: filepath.Join(d.Root, "host-work"),
		}
	}
}
