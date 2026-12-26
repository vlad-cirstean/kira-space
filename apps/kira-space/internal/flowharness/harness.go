// Package flowharness boots the real composition root (internal/appwire) over a temporary home for
// flow tests at the IPC boundary. Only _test.go files import it.
// Real: git, SQLite, PTYs, file watchers, phone HTTP server, cipher, adapter host, Docker engine,
// local HTTP/HTTPS/gRPC servers (servers.go). Faked: claude and gh CLIs, native dialogs, browser,
// power assertion, OS authentication, claude MCP installer, LAN detection, window manager.
// Settings stay at defaults; a test changes one only through SettingsService.Set, as the UI does.
//
//	func TestSomething(t *testing.T) {
//		app := flowharness.New(t)
//		repo := app.NewRepo("proj")
//		repo.Commit("first", map[string]string{"a.txt": "a\n"})
//		gs := app.OpenGitStream()
//		var res gitrpc.RepoOpenResult
//		gs.MustRequest("repo.open", map[string]any{"path": repo.Dir}, &res)
//		...
//	}
package flowharness

import (
	"database/sql"
	"fmt"
	"net/netip"
	"os"
	"os/exec"
	"path/filepath"
	"regexp"
	"strconv"
	"strings"
	"testing"
	"testing/fstest"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/ade"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appwire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/channeltypes"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/config"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/dbmcp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/filehandlers"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/githost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/githost/azure"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/githost/github"
	githostproviders "github.com/kirathecat/kira-studio/apps/kira-space/internal/githost/providers"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/lannet"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/localauth"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/agentsandbox"
	"github.com/kirathecat/kira-studio/internal/agentsandbox/sandboxtest"
	"github.com/kirathecat/kira-studio/internal/appupdate"
	"github.com/kirathecat/kira-studio/internal/boundmethods"
	"github.com/kirathecat/kira-studio/internal/configfs"
	"github.com/kirathecat/kira-studio/internal/docker"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/harness/claude"
	"github.com/kirathecat/kira-studio/internal/harness/opencode"
	"github.com/kirathecat/kira-studio/internal/harness/providers"
	"github.com/kirathecat/kira-studio/internal/loginshell"
	"github.com/kirathecat/kira-studio/internal/scriptruns"
	"github.com/kirathecat/kira-studio/internal/secrets"
	"github.com/kirathecat/kira-studio/internal/testx"
)

var dbMcpPortRe = regexp.MustCompile(`:(\d+)/mcp`)

type options struct {
	updateChecker   *appupdate.Checker
	noSecretStore   bool
	smartTimeout    time.Duration
	sandbox         agentsandbox.Enforcer
	scheduleTimeout time.Duration
	clock           scriptruns.Clock
	mobileNow       func() time.Time
	taskNow         func() time.Time
	noGh            bool
	fakeDocker      bool
	azure           *azure.Options
	gitHosts        []githost.Provider
	noClaude        bool
	openCode        bool
	fileHandlers    filehandlers.Registry
	trackerGrace    time.Duration
	restoreWindow   time.Duration
	taskWait        time.Duration
	providers       []harness.Provider
	crSync          gitsession.CRSyncConfig
	wayland         bool
	windowFocus     bool
	dockerExtra     []docker.Option
	dbMcpLimits     []dbmcp.Limit
	heldCaps        *[2]int
	approvalTimeout time.Duration
	runner          bool
	hosts           bool
	loginShell      bool
	gitGate         string
}

// WithGitGate puts a git wrapper first on PATH: `worktree add` and `worktree remove` log
// `start <repo>` to dir/log, wait for dir/release, log `end <repo>`, then run real git. A file
// dir/fail-<repo dir name> makes that repo's `worktree remove` exit 1. Other commands run at once.
func WithGitGate(dir string) Opt { return func(o *options) { o.gitGate = dir } }

// WithoutSecretStore boots with an unavailable cipher on every OS.
func WithoutSecretStore() Opt { return func(o *options) { o.noSecretStore = true } }

// Opt tweaks New.
type Opt func(*options)

// WithFileHandlers swaps the default-app seam for a fake; without it default apps are unsupported.
func WithFileHandlers(r filehandlers.Registry) Opt { return func(o *options) { o.fileHandlers = r } }

// WithFakeDocker links the test binary as `docker`, answered by the scenario's Docker rules.
func WithFakeDocker() Opt { return func(o *options) { o.fakeDocker = true } }

// WithoutGh leaves gh off PATH entirely, system installs included.
func WithoutGh() Opt { return func(o *options) { o.noGh = true } }

// WithAzure replaces the Azure Repos provider's az seams; without it no az is found.
func WithAzure(o azure.Options) Opt { return func(opts *options) { opts.azure = &o } }

// WithGitHost registers an extra code-host provider after GitHub and Azure Repos.
func WithGitHost(p githost.Provider) Opt {
	return func(o *options) { o.gitHosts = append(o.gitHosts, p) }
}

// WithChangeRequestSync replaces the manual default sync config, so a test drives each run through
// branch.syncChangeRequests.
func WithChangeRequestSync(c gitsession.CRSyncConfig) Opt { return func(o *options) { o.crSync = c } }

// WithWayland makes the capture hotkey report a Wayland session.
func WithWayland() Opt { return func(o *options) { o.wayland = true } }

// WithSessionRestoreWindow shortens how long after boot the restore dialog may open itself.
func WithSessionRestoreWindow(d time.Duration) Opt { return func(o *options) { o.restoreWindow = d } }

// WithOpenCode puts the fake opencode on PATH; else AgentService.List reports it not found.
func WithOpenCode() Opt { return func(o *options) { o.openCode = true } }

// WithTrackerGrace shortens the ADE tracker's grace window after a TUI spawn (30s default).
func WithTrackerGrace(d time.Duration) Opt { return func(o *options) { o.trackerGrace = d } }

// WithSandbox swaps the OS sandbox enforcer for a test one.
func WithSandbox(e agentsandbox.Enforcer) Opt { return func(o *options) { o.sandbox = e } }

func WithSmartTimeout(d time.Duration) Opt { return func(o *options) { o.smartTimeout = d } }

// WithScheduleTimeout replaces every headless scheduled run's timeout.
func WithScheduleTimeout(d time.Duration) Opt { return func(o *options) { o.scheduleTimeout = d } }

// WithUpdateChecker replaces the app update checker (a dev build never checks).
func WithUpdateChecker(c *appupdate.Checker) Opt { return func(o *options) { o.updateChecker = c } }

// WithMobileClock drives the phone server's pairing windows, device expiry and rate limits.
func WithMobileClock(now func() time.Time) Opt { return func(o *options) { o.mobileNow = now } }

// WithTaskClock drives the task board's clock: restart windows and event times.
func WithTaskClock(now func() time.Time) Opt { return func(o *options) { o.taskNow = now } }

func WithClock(c scriptruns.Clock) Opt { return func(o *options) { o.clock = c } }

// WithTaskRequestWait bounds how long create_task waits for the user.
func WithTaskRequestWait(d time.Duration) Opt { return func(o *options) { o.taskWait = d } }

// WithProvider registers test-only agent providers next to claude, in order.
func WithProvider(ps ...harness.Provider) Opt { return func(o *options) { o.providers = ps } }

// WithWindowFocus replaces the window registry's focus state and raise with App.Focus.
func WithWindowFocus() Opt { return func(o *options) { o.windowFocus = true } }

func WithDockerOptions(opts ...docker.Option) Opt {
	return func(o *options) { o.dockerExtra = append(o.dockerExtra, opts...) }
}

// WithDbMcpLimits adds run_query limits no real engine trips deterministically.
func WithDbMcpLimits(ls ...dbmcp.Limit) Opt {
	return func(o *options) { o.dbMcpLimits = append(o.dbMcpLimits, ls...) }
}

// WithApprovalHeldCaps replaces the DB MCP held result caps (per result, total), in bytes.
func WithApprovalHeldCaps(perResult, total int) Opt {
	return func(o *options) { o.heldCaps = &[2]int{perResult, total} }
}

// WithApprovalTimeout replaces how long a DB MCP approval waits.
func WithApprovalTimeout(d time.Duration) Opt { return func(o *options) { o.approvalTimeout = d } }

// WithLoginShell makes children that run user code (git hooks, exec CLIs) see the login shell's
// environment; the test sets SHELL to a fake before New. Default: the test process environment.
func WithLoginShell() Opt { return func(o *options) { o.loginShell = true } }

type noGhLocator struct{}

type noAzLocator struct{}

func (noAzLocator) Locate(string) (string, []string, bool) {
	return "", []string{"az (on PATH)"}, false
}

func (noGhLocator) Locate(string) (string, []string, bool) {
	return "", []string{"gh (on PATH)"}, false
}

type App struct {
	t         *testing.T
	runnerSrc string
	runnerVer string // daemon version of the next boot; "" is runnerVersion
	// hostStandIn is the engine behind the Docker hosts; nil without WithHosts.
	hostStandIn *standIn
	// Root is the short temp root: t.TempDir paths on macOS exceed the 104-byte unix socket limit.
	Root, Home, SpaceHome, Work, BinDir, FakeDir string
	dbMcpPort                                    int

	W          *appwire.Wired
	Events     *Events
	Browser    *Browser
	FileOpener *FileOpener
	// Editor records the VS Code launches of the task file view.
	Editor *EditorLauncher
	// ImageClipboard records multi-image clipboard writes; off until SetMulti(true).
	ImageClipboard *ImageClipboard
	Dialogs        *Dialogs
	WindowMgr      *WindowManager
	KeepAwake      *KeepAwakeDriver
	// McpInstaller, OSAuth, Focus and ProofWindows fake the DB MCP install, OS authentication,
	// window raise and proof window shell.
	McpInstaller *McpInstaller
	OSAuth       *OSAuth
	Focus        *WindowFocus
	ProofWindows *ProofShell
	// Clipboard and Shortcuts fake the capture hotkey's OS seams.
	Clipboard *Clipboard
	Shortcuts *Shortcuts

	db      *storage.DB
	repos   *repos.Repos
	stopped bool
	// beforeBoot runs once on the next build's database, before repos wrap it.
	beforeBoot func(*sql.DB)
	built      int
	scenario   fakeagent.Scenario
	opts       options
}

// New boots the app, skipped without git on PATH, and tears down in main's order at cleanup.
func New(t *testing.T, opts ...Opt) *App {
	t.Helper()
	testx.SkipWithoutGit(t)
	var o options
	for _, opt := range opts {
		opt(&o)
	}
	if o.crSync == (gitsession.CRSyncConfig{}) {
		o.crSync = gitsession.CRSyncConfig{
			Disabled: true, MinGap: time.Nanosecond, ChecksInterval: time.Nanosecond,
			BackoffInitial: 20 * time.Millisecond, BackoffMax: 100 * time.Millisecond,
		}
	}
	runnerSrc := ""
	if o.runner {
		runnerSrc = buildRunner(t)
	}
	root, err := os.MkdirTemp("", "ksf")
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = os.RemoveAll(root) })
	if o.noClaude {
		t.Cleanup(claude.SetSystemPaths())
	}
	if !o.openCode {
		t.Cleanup(opencode.SetSystemPaths())
	}
	a := &App{
		t: t, Root: root, runnerSrc: runnerSrc,
		Home: filepath.Join(root, "home"), SpaceHome: filepath.Join(root, "space"),
		Work:   filepath.Join(root, "work"),
		BinDir: filepath.Join(root, "bin"), FakeDir: filepath.Join(root, "fake"),
		Events: newEvents(), Browser: &Browser{}, FileOpener: &FileOpener{}, Editor: &EditorLauncher{}, ImageClipboard: &ImageClipboard{}, Dialogs: &Dialogs{}, WindowMgr: newWindowManager(),
		KeepAwake: &KeepAwakeDriver{}, McpInstaller: &McpInstaller{}, OSAuth: &OSAuth{}, Focus: &WindowFocus{},
		ProofWindows: &ProofShell{}, Clipboard: &Clipboard{}, Shortcuts: newShortcuts(),
	}
	for _, d := range []string{a.Home, a.Work, a.BinDir, a.FakeDir} {
		if err := os.MkdirAll(d, 0o755); err != nil {
			t.Fatal(err)
		}
	}
	if o.hosts {
		if a.hostStandIn, err = newStandIn(root, runnerSrc); err != nil {
			t.Fatal(err)
		}
	}
	a.opts = o
	a.writeHome()
	a.writeBin(o)
	t.Setenv("KIRA_SPACE_HOME", a.SpaceHome)
	t.Setenv("HOME", a.Home)
	t.Setenv("XDG_CONFIG_HOME", filepath.Join(a.Home, ".config"))
	t.Setenv("GIT_CONFIG_NOSYSTEM", "1")
	t.Setenv("GIT_CONFIG_GLOBAL", filepath.Join(a.Home, ".gitconfig"))
	t.Setenv("PATH", a.BinDir+string(os.PathListSeparator)+a.pathTail(o))
	t.Setenv("TZ", "UTC")
	if a.opts.noSecretStore {
		t.Setenv("KIRA_INSECURE_SECRETS", "")
	} else {
		t.Setenv("KIRA_INSECURE_SECRETS", "1")
	}
	t.Setenv(fakeagent.EnvDir, a.FakeDir)
	t.Setenv(fakeagent.EnvScenario, a.scenario.Encode())
	a.writeScenarioFile()
	useDockerHost(t)
	a.build()
	// Cleanups run last in, first out: the app stops first, then the daemons it left, so a stopping
	// app cannot start a daemon again behind the kill.
	if runnerSrc != "" {
		t.Cleanup(a.stopRunner)
	}
	t.Cleanup(a.stop)
	return a
}

// writeHome writes a git identity and the PTY login-shell PATH fix: login shells reorder PATH,
// losing an env prefix.
func (a *App) writeHome() {
	gitconfig := "[user]\n\tname = Test Author\n\temail = author@example.com\n[init]\n\tdefaultBranch = main\n" +
		"[commit]\n\tgpgsign = false\n[protocol \"file\"]\n\tallow = always\n"
	if err := os.WriteFile(filepath.Join(a.Home, ".gitconfig"), []byte(gitconfig), 0o644); err != nil {
		a.t.Fatal(err)
	}
	profile := fmt.Sprintf("export PATH=%q:\"$PATH\"\n", a.BinDir)
	for _, f := range []string{".bash_profile", ".zprofile", ".profile"} {
		if err := os.WriteFile(filepath.Join(a.Home, f), []byte(profile), 0o644); err != nil {
			a.t.Fatal(err)
		}
	}
}

// writeBin links the test binary as claude, gh and kubectl; Main plays the fake agent under either
// name.
func (a *App) writeBin(o options) {
	self, err := os.Executable()
	if err != nil {
		a.t.Fatal(err)
	}
	tools := []string{"fake-mcp", "kubectl", fakeagent.Persona}
	if !o.noClaude {
		tools = append(tools, "claude")
	}
	if o.openCode {
		tools = append(tools, "opencode")
	}
	if o.fakeDocker {
		tools = append(tools, "docker")
	}
	if !o.noGh {
		tools = append(tools, "gh")
	}
	for _, tool := range tools {
		if err := os.Symlink(self, filepath.Join(a.BinDir, tool)); err != nil {
			a.t.Fatal(err)
		}
	}
	if o.gitGate != "" {
		a.writeGitGate(o.gitGate)
	}
}

// pathTail is the inherited PATH, or for WithoutGh/WithoutClaude a wrapper directory for every
// executable except gh and claude.
func (a *App) pathTail(o options) string {
	inherited := os.Getenv("PATH")
	if _, err := exec.LookPath("opencode"); err != nil || o.openCode {
		if !o.noGh && !o.noClaude {
			return inherited
		}
	}
	clean := filepath.Join(a.Root, "pathbin")
	if err := os.MkdirAll(clean, 0o755); err != nil {
		a.t.Fatal(err)
	}
	for _, dir := range filepath.SplitList(inherited) {
		entries, err := os.ReadDir(dir)
		if err != nil {
			continue
		}
		for _, e := range entries {
			name := e.Name()
			if name == "gh" || name == "claude" || name == "opencode" || e.IsDir() {
				continue
			}
			target := filepath.Join(dir, name)
			if st, err := os.Stat(target); err != nil || st.Mode()&0o111 == 0 {
				continue
			}
			wrapper := filepath.Join(clean, name)
			if _, err := os.Lstat(wrapper); err == nil {
				continue
			}
			_ = os.WriteFile(wrapper, []byte("#!/bin/sh\nexec "+shellQuote(target)+" \"$@\"\n"), 0o755)
		}
	}
	return clean
}

func shellQuote(s string) string { return "'" + strings.ReplaceAll(s, "'", `'\''`) + "'" }

func loopbackNetwork() lannet.Network {
	addr := netip.MustParsePrefix("127.0.0.1/8")
	return lannet.Network{
		Interface: "lo", Addr: addr,
		Identity: lannet.Identity{
			Subnet: addr.Masked(), RouterIP: netip.MustParseAddr("127.0.0.254"), RouterMAC: "02:00:00:00:00:01",
		},
	}
}

func (a *App) ConfigDir(module string) string { return configfs.ModuleDir(a.SpaceHome, module) }

func (a *App) build() {
	a.t.Helper()
	if err := config.EnsureLayout(); err != nil {
		a.t.Fatalf("ensure layout: %v", err)
	}
	db, err := storage.Open()
	if err != nil {
		a.t.Fatalf("storage.Open: %v", err)
	}
	// Never the OS keychain: on macOS its first write blocks on a prompt.
	cipher := secrets.NewInsecure(!a.opts.noSecretStore)
	if !a.opts.noSecretStore && !cipher.Status().Available {
		a.t.Fatalf("cipher unavailable: %+v", cipher.Status())
	}
	if a.beforeBoot != nil {
		a.beforeBoot(db.DB)
		a.beforeBoot = nil
	}
	r, err := repos.New(db.DB)
	if err != nil {
		a.t.Fatalf("repos.New: %v", err)
	}
	// Packages run in parallel so they cannot share DefaultPort; a restart keeps its port so client
	// sessions reconnect.
	dbMcpPort := dbmcp.EphemeralPort
	if a.dbMcpPort != 0 {
		dbMcpPort = a.dbMcpPort
	}
	var focus appwire.WindowFocus
	if a.opts.windowFocus {
		focus = a.Focus
	}
	a.db, a.repos, a.stopped = db, r, false
	if a.opts.sandbox == nil {
		// Same on every OS: flows never depend on the host's real Seatbelt.
		a.opts.sandbox = &sandboxtest.Fake{Dir: a.t.TempDir(), NotEnforced: true}
	}
	var ghOptions github.Options
	if a.opts.noGh {
		ghOptions.Locator = noGhLocator{}
	}
	var registry *harness.Registry
	if len(a.opts.providers) > 0 {
		registry = providers.New(a.opts.providers...)
	}
	az := azure.Options{Locator: noAzLocator{}}
	if a.opts.azure != nil {
		az = *a.opts.azure
	}
	a.W, err = appwire.Build(appwire.Options{
		Runner: a.runnerOptions(), UpdateChecker: a.opts.updateChecker, Cipher: cipher, DbMcpPort: dbMcpPort,
		Authorizer:   localauth.New(time.Now, a.OSAuth.evaluate, a.OSAuth.isAvailable),
		McpInstaller: a.McpInstaller, WindowFocus: focus, DockerExtra: a.opts.dockerExtra,
		UserEnv:   loginshell.NewUserEnv(loginshell.UserEnvOptions{Probe: a.opts.loginShell}),
		Providers: registry,
		GitHosts:  githostproviders.New(ghOptions, append([]githost.Provider{azure.New(az)}, a.opts.gitHosts...)...), TrackerGrace: a.opts.trackerGrace, SessionRestoreWindow: a.opts.restoreWindow, TaskRequestWait: a.opts.taskWait, SmartTimeout: a.opts.smartTimeout, Sandbox: a.opts.sandbox, ScheduleTimeout: a.opts.scheduleTimeout, Clock: a.opts.clock, MobileNow: a.opts.mobileNow, TaskNow: a.opts.taskNow, ChangeRequestSync: a.opts.crSync,
		// Disabled: only Refresh observes tracked items.
		CRWatch: ade.CRWatchConfig{Disabled: true},
		Repos:   r, DB: db, Emitter: channeltypes.Checked(a.Events, func(err error) { a.t.Error(err) }), Browser: a.Browser, FileOpener: a.FileOpener, TaskRevealer: a.FileOpener, Editor: a.Editor, ImageClipboard: a.ImageClipboard, Dialogs: a.Dialogs,
		Locator: gitclient.NewHostLocator(), KeepAwakeDriver: a.KeepAwake, FileHandlers: a.opts.fileHandlers,
		MobileAssets: fstest.MapFS{"index.html": {Data: []byte("<!doctype html><title>phone</title>")}},
		MobileIsLAN:  func(ip netip.Addr) bool { return ip.IsLoopback() },
		MobileDetect: func() (lannet.Network, error) { return loopbackNetwork(), nil },
		MobileFind: func(id lannet.Identity) (lannet.Network, error) {
			n := loopbackNetwork()
			if id != n.Identity {
				return lannet.Network{}, lannet.ErrAway
			}
			return n, nil
		},
	})
	if err != nil {
		a.t.Fatalf("build app: %v", err)
	}
	a.W.DbMcp.Limits = append(a.W.DbMcp.Limits, a.opts.dbMcpLimits...)
	if c := a.opts.heldCaps; c != nil {
		a.W.DbMcp.Approvals.SetHeldCaps(c[0], c[1])
	}
	if d := a.opts.approvalTimeout; d > 0 {
		a.W.DbMcp.Approvals.SetTimeout(d)
	}
	a.W.Proof.Shell = a.ProofWindows
	// The cookie jar is process-global in httpclient.
	if err := a.W.Http.ClearCookies(); err != nil {
		a.t.Fatalf("clear cookies: %v", err)
	}
	a.Shortcuts.reset()
	a.W.BindShell(appwire.ShellHooks{
		OpenPopup: a.WindowMgr.openPopup, Clipboard: a.Clipboard.Text, Shortcuts: a.Shortcuts,
		Wayland:    func() bool { return a.opts.wayland },
		OpenWindow: a.WindowMgr.OpenWindow, OpenNewWindow: a.WindowMgr.openNew, OpenNewWindowKeyed: a.WindowMgr.openKeyed,
		CloseWindow: a.WindowMgr.CloseWindow, FocusWindow: a.WindowMgr.FocusWindow,
		SetWindowTitle: a.WindowMgr.SetWindowTitle, AppFocused: a.WindowMgr.AppFocused,
		OpenTornWindow: a.WindowMgr.openTorn, WindowGeometry: a.WindowMgr.geometry, WindowLive: a.WindowMgr.live,
	})
	a.built++
}

func (a *App) stop() {
	if a.stopped {
		return
	}
	a.stopped = true
	a.W.BeforeFlush()
	a.W.Teardown()
}

// Quit runs the app-quit sequence: BeforeFlush, Teardown, then ServiceShutdown on each bound
// service, as Wails does.
func (a *App) Quit(t testing.TB) {
	t.Helper()
	a.stop()
	svcs := a.W.Bound()
	for i := len(svcs) - 1; i >= 0; i-- {
		if s, ok := svcs[i].Instance().(boundmethods.Shutdowner); ok {
			if err := s.ServiceShutdown(); err != nil {
				t.Errorf("ServiceShutdown: %v", err)
			}
		}
	}
}

// Restart tears the app down and rebuilds it on the same home; earlier streams and services are
// dead.
func (a *App) Restart() { a.RestartAfter(nil) }

// RestartAfter is Restart running between on the reopened database before anything boots on it.
func (a *App) RestartAfter(between func(*sql.DB)) {
	a.t.Helper()
	if m := dbMcpPortRe.FindStringSubmatch(a.W.DbMcp.Status().Command); m != nil {
		a.dbMcpPort, _ = strconv.Atoi(m[1])
	}
	a.Quit(a.t)
	a.beforeBoot = between
	a.build()
}

// CloseWindow runs what closing a window runs: each BeforeClose hook, terminal registry
// CloseWindow, then each OnWindowClosing hook.
func (a *App) CloseWindow(key string) {
	for _, hook := range a.W.BeforeClose {
		hook(key)
	}
	a.WindowMgr.forget(key)
	a.W.TermRegistry.CloseWindow(key)
	for _, hook := range a.W.OnWindowClosing {
		hook(key)
	}
}

// Unregister drops the test provider from the next boot (Restart).
func (a *App) Unregister() { a.opts.providers = nil }

// Repos is the live application's storage, for tests of a boot step no bound call reaches.
func (a *App) Repos() *repos.Repos { return a.repos }

// DB is the live application database, for tests that plant or inspect rows no bound call reaches.
func (a *App) DB() *sql.DB { return a.db.DB }

// Scenario installs the fake agent's scenario; later processes read it.
func (a *App) Scenario(s fakeagent.Scenario) {
	a.t.Helper()
	a.scenario = s
	a.t.Setenv(fakeagent.EnvScenario, s.Encode())
	a.writeScenarioFile()
}

// writeScenarioFile mirrors the scenario for the fake kubectl and docker, which run without the
// harness environment.
func (a *App) writeScenarioFile() {
	if err := os.WriteFile(filepath.Join(a.FakeDir, "scenario.json"), []byte(a.scenario.Encode()), 0o644); err != nil {
		a.t.Fatal(err)
	}
}

func (a *App) NewRepo(name string) *Repo {
	a.t.Helper()
	return NewRepo(a.t, filepath.Join(a.Work, name))
}

func (a *App) NewBare(name string) *Bare {
	a.t.Helper()
	return BareRemote(a.t, filepath.Join(a.Work, name+".git"))
}

func (a *App) NewHistory(name string, spec HistorySpec) *Repo {
	a.t.Helper()
	return History(a.t, filepath.Join(a.Work, name), spec)
}
