// Package appwire is the composition root; main and flowharness both call Build, so tests wire like
// production.
package appwire

import (
	"context"
	"fmt"
	"io"
	"io/fs"
	"log/slog"
	"net/netip"
	"path/filepath"
	"slices"
	"sync"
	"sync/atomic"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapterhost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/ade"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/agentnotify"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/agentrunner"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/agentusage"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/apifiles"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appcore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/block"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/blockcore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/buildinfo"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/cliprobe"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/codeworkspace"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/config"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/configsync"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/connfiles"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/dbmcp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/environments"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/filehandlers"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitcred"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/githost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/githost/azure"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/githost/github"
	githostproviders "github.com/kirathecat/kira-studio/apps/kira-space/internal/githost/providers"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	hostspkg "github.com/kirathecat/kira-studio/apps/kira-space/internal/hosts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/hosts/hostplace"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/keptvars"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/lannet"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/livework"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/localauth"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/mobileterm"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/mobileweb"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/openedfiles"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/prepared"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/proof"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/repocfg"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/sessionrestore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/agentcfg"
	"github.com/kirathecat/kira-studio/internal/agentctx"
	"github.com/kirathecat/kira-studio/internal/agentport"
	"github.com/kirathecat/kira-studio/internal/agentsandbox"
	"github.com/kirathecat/kira-studio/internal/appevent"
	"github.com/kirathecat/kira-studio/internal/approvals"
	"github.com/kirathecat/kira-studio/internal/appupdate"
	"github.com/kirathecat/kira-studio/internal/configfs"
	"github.com/kirathecat/kira-studio/internal/docker"
	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/harness/agentsvc"
	"github.com/kirathecat/kira-studio/internal/harness/providers"
	"github.com/kirathecat/kira-studio/internal/keepawake"
	"github.com/kirathecat/kira-studio/internal/llmprompts"
	"github.com/kirathecat/kira-studio/internal/loginshell"
	"github.com/kirathecat/kira-studio/internal/metrics"
	"github.com/kirathecat/kira-studio/internal/procroots"
	"github.com/kirathecat/kira-studio/internal/prompts"
	"github.com/kirathecat/kira-studio/internal/scriptruns"
	"github.com/kirathecat/kira-studio/internal/scripts"
	"github.com/kirathecat/kira-studio/internal/secrets"
	"github.com/kirathecat/kira-studio/internal/shell"
	"github.com/kirathecat/kira-studio/internal/terminal"
	"github.com/kirathecat/kira-studio/internal/windowsvc"
)

// Options carries the OS seams main owns.
type Options struct {
	// Runner puts agent terminals on the local kira-runner; nil keeps them on local PTYs.
	Runner *RunnerOptions
	Repos  *repos.Repos
	// UpdateChecker replaces the update checker (flow tests); nil builds one.
	UpdateChecker *appupdate.Checker
	// Authorizer is shared by connections and variables, so a reveal grace is too; nil builds one.
	// one.
	Authorizer *localauth.Authorizer
	// Block builds the Go block over the core's doors; nil builds it in this process.
	Block func(blockcore.Out) (block.Surface, error)
	// Cipher seals secret values; nil uses the keychain.
	Cipher *secrets.Cipher
	// DB is closed last, after Repos.
	DB *storage.DB
	// Emitter is the window event sink.
	Emitter appevent.Emitter
	Browser bridge.Browser
	// FileOpener opens or reveals a proof folder.
	FileOpener bridge.ProofRevealer
	// TaskRevealer and Editor serve the task file view's Reveal and Open in VS Code; nil disables
	// them (-tags server build).
	TaskRevealer bridge.TaskRevealer
	Editor       bridge.EditorLauncher
	// ImageClipboard writes several images to the clipboard; nil means none.
	ImageClipboard bridge.ProofClipboard
	Dialogs        bridge.Dialogs
	// Locator resolves git.gitPath.
	Locator         cliprobe.Locator
	KeepAwakeDriver keepawake.Driver
	// FileHandlers is the default-app seam; nil disables changes.
	FileHandlers filehandlers.Registry
	MobileAssets fs.FS
	// MobileIsLAN, MobileDetect, MobileFind and MobilePoll are the phone server's network seams;
	// zero in production.
	MobileIsLAN  func(netip.Addr) bool
	MobileDetect func() (lannet.Network, error)
	MobileFind   func(lannet.Identity) (lannet.Network, error)
	MobilePoll   time.Duration
	// MobileNow is the phone clock; nil is time.Now.
	MobileNow func() time.Time
	// TaskNow is the task board clock; nil is time.Now.
	TaskNow func() time.Time
	// GitHosts are the code-host providers; nil means GitHub and Azure Repos.
	GitHosts *githost.Registry
	// TrackerGrace is how long the tracker waits before reading a TUI session as stopped.
	// keeps the default.
	TrackerGrace time.Duration
	// SessionRestoreWindow is how long after start the restore dialog may open itself (zero: 2
	// minutes).
	SessionRestoreWindow time.Duration
	// TaskRequestWait is how long create_task waits for the user; 0 keeps the default (10 minutes).
	TaskRequestWait time.Duration
	// Sandbox confines headless agents; nil uses the OS enforcer.
	Sandbox agentsandbox.Enforcer
	// SmartTimeout replaces every smart script's timeout (flow-test seam); 0 keeps each script's.
	SmartTimeout time.Duration
	// ScheduleTimeout replaces every headless scheduled run's timeout, and Clock drives the
	// scheduler (flow-test seams).
	ScheduleTimeout time.Duration
	Clock           scriptruns.Clock
	// Providers is the agent harness registry; nil is providers.New().
	Providers *harness.Registry
	// ChangeRequestSync tunes the change request index sync (flow-test seam); zero is production.
	ChangeRequestSync gitsession.CRSyncConfig
	// CRWatch tunes the change request watcher (flow-test seam); zero is production.
	CRWatch ade.CRWatchConfig
	// McpInstaller installs the DB MCP server into the agent config; nil uses the active
	// provider's.
	McpInstaller harness.MCPInstaller
	// DockerExtra appends docker options (flow-test seam).
	DockerExtra []docker.Option
	// UserEnv is the environment of children that run user code (git and its hooks, exec CLIs); nil
	// probes the login shell.
	UserEnv *loginshell.UserEnv
	// DbMcpPort overrides dbmcp.DefaultPort; zero keeps it.
	DbMcpPort int
	// ConfigSyncWrite replaces how a shared config apply writes a file; nil keeps the default.
	ConfigSyncWrite func(path string, data []byte) error
	// UpdateWaitPID is the process an update waits for; 0 means this one.
	UpdateWaitPID int
	// WindowFocus replaces the registry's focus state and raise (flow-test seam); nil keeps the
	// registry.
	WindowFocus WindowFocus
}

type WindowFocus interface {
	Focused(key string) bool
	Focus(key string) bool
}

type focusWindows struct {
	*shell.WindowRegistry
	focus WindowFocus
}

func (f focusWindows) Focused(key string) bool { return f.focus.Focused(key) }
func (f focusWindows) Focus(key string) bool   { return f.focus.Focus(key) }

// ShellHooks completes the window-manager seams once the shell exists; unset ones default to the
// window registry.
type ShellHooks struct {
	OpenWindow    func(rec shell.WindowRecord)
	OpenNewWindow func()
	// OpenNewWindowKeyed opens a window under key.
	OpenNewWindowKeyed func(key string)
	CloseWindow        func(key string) bool
	FocusWindow        func(key string) bool
	SetWindowTitle     func(key, title string)
	// AppFocused reports whether any window is key; nil uses the registry.
	AppFocused func() bool
	// OpenPopup, Clipboard and Shortcuts serve capture (popup, clipboard text, hotkey); nil leaves
	// capture inert.
	OpenPopup func(key string)
	Clipboard func() (string, bool)
	Shortcuts shell.GlobalShortcuts
	// Wayland overrides shell.IsWayland; nil reads the environment.
	Wayland func() bool
	// OpenTornWindow opens a window for a moved tab; nil Bounds cascades.
	OpenTornWindow func(rec shell.WindowRecord)
	WindowGeometry func() []shell.WindowGeom
	// WindowLive reports whether key is an open window; nil uses the registry.
	WindowLive func(key string) bool
}

type Wired struct {
	Repos           *repos.Repos
	Deps            appcore.Deps
	Events          *bridge.Events
	Emitter         appevent.Emitter
	Windows         *shell.WindowRegistry
	Prompts         *prompts.Router
	CloseFlush      *shell.CloseFlushCoordinator
	Quitter         *shell.Quitter
	CredentialRelay *gitcred.Relay

	Git          gitWired
	Tracker      *ade.Tracker
	AgentHooks   *harness.Hooks
	AgentNotify  *agentnotify.Notifier
	TermBroker   *mobileterm.Broker
	TermRegistry *terminal.Registry
	// AgentRunner is nil when agents run on local PTYs.
	AgentRunner *agentrunner.Host
	// AgentFleet routes between AgentRunner and the Docker hosts' runners; nil with AgentRunner.
	AgentFleet *agentrunner.Fleet
	// HostPlace is where host tasks seed, store and launch; nil without a runner.
	HostPlace     *hostplace.Place
	HostsMgr      *hostspkg.Manager
	hostStore     *hostspkg.Store
	AdeBoard      *ade.TaskBoard
	KeepAwakeCtl  *keepawake.Controller
	Metrics       *metrics.Ticker
	UpdateInstall *appupdate.Installer

	GitWindows      *bridge.GitWindows
	GitSvc          *bridge.GitService
	GitCredential   *bridge.GitCredentialService
	GitHost         *bridge.GitHostService
	Capture         *bridge.CaptureService
	Link            *bridge.LinkService
	Files           *bridge.FilesService
	Settings        *bridge.SettingsService
	Layout          *bridge.LayoutService
	Tabs            *bridge.TabsService
	CustomScripts   *bridge.CustomScriptsService
	ScriptRuns      *bridge.ScriptRunsService
	SessionRestore  *bridge.SessionRestoreService
	runs            *scriptruns.Service
	sched           *scriptruns.Scheduler
	runLoader       *scripts.Loader
	Terminal        *bridge.TerminalService
	AdeTask         *bridge.AdeTaskService
	Ops             *bridge.OpsService
	Lifecycle       *bridge.LifecycleService
	Work            *livework.Service // the live work a quit or Stop all ends
	WorkSvc         *bridge.WorkService
	HostsSvc        *bridge.HostsService
	KeepAwake       *bridge.KeepAwakeService
	Mobile          *bridge.MobileAccessService
	WindowsSvc      *bridge.WindowsService
	PromptsSvc      *bridge.PromptsService
	ApprovalsSvc    *bridge.ApprovalsService
	Approvals       *approvals.Queue
	Prepared        *prepared.Store
	PreparedSvc     *bridge.PreparedService
	LlmPromptsSvc   *bridge.LlmPromptsService
	Update          *bridge.UpdateService
	CodeWorkspace   *bridge.CodeWorkspaceService
	OpenedFiles     *openedfiles.Service
	OpenedFilesSvc  *bridge.OpenedFilesService
	ConfigSync      *configsync.Service
	ConfigSyncSvc   *bridge.ConfigSyncService
	FileHandlersSvc *bridge.FileHandlersService
	AgentNotifySvc  *bridge.AgentNotifyService
	AgentUsage      *agentusage.Service
	AgentUsageSvc   *bridge.AgentUsageService
	// Agents resolves the active provider.
	Agents   harness.Selector
	AgentSvc *bridge.AgentService
	// AgentContext is every launch's shared context.
	AgentContext     *agentctx.Store
	AgentContextSvc  *bridge.AgentContextService
	AgentSettingsSvc *bridge.AgentSettingsService
	// RepoConfig holds repo settings files; RepoConfigSvc edits them.
	RepoConfig    *repocfg.Store
	RepoConfigSvc *bridge.RepoConfigService
	// AgentPort moves a provider's user-level agent config.
	AgentPort    *agentport.Service
	AgentPortSvc *bridge.AgentPortService
	// AgentSettings is every launch's agent settings; AgentSecrets holds the values it references.
	AgentSettings *agentcfg.Store
	AgentSecrets  *agentcfg.SecretStore

	// Database module: the services over the one database.
	Router           *adapterhost.Router
	App              *bridge.AppService
	Connections      *bridge.ConnectionsService
	MaskRules        *bridge.MaskRulesService
	ConnectionConfig *bridge.ConnectionConfigService
	// ConnectionFiles is the connections folder behind Connections, Filters, Schema and MaskRules.
	ConnectionFiles *connfiles.Loader
	Tree            *bridge.TreeService
	Console         *bridge.ConsoleService
	Filters         *bridge.FiltersService
	Queries         *bridge.QueriesService
	Schema          *bridge.SchemaService
	Http            *bridge.HttpService
	Grpc            *bridge.GrpcService
	Collections     *bridge.CollectionsService
	Variables       *bridge.VariablesService
	ApiConfig       *bridge.ApiConfigService
	VariablesEdit   *bridge.VariablesEditService
	Environments    *bridge.EnvironmentsService
	ApiFiles        *apifiles.Store
	EnvFiles        *environments.Store
	ResponseHistory *bridge.ResponseHistoryService
	GrpcHistory     *bridge.GrpcHistoryService
	DataGrip        *bridge.DataGripService
	DbMcp           *bridge.DbMcpService
	// DbMcpSessions mints per-session Studio server grants, for flows.
	DbMcpSessions *dbmcp.SessionPool
	// Kept is the in-memory kept variable store.
	Kept     *keptvars.Store
	KeptVars *bridge.KeptVarsService
	Docker   *bridge.DockerService
	Proof    *bridge.ProofService
	// ProofStore backs Proof and the DB MCP proof tools.
	ProofStore *proof.Service
	// ReviewAgents moves the orchestrator terminal in and out of review windows.
	ReviewAgents *bridge.ReviewAgents
	// BeforeClose are the hooks the shell runs before a closing window's terminals close.
	BeforeClose []func(string)
	// OnWindowClosing are the Studio window-close hooks the shell runs.
	OnWindowClosing []func(string)

	proofShell *registryShell
	execGit    *dbmcp.LateGit // bound to the task board once it exists
	block      *block.Block
	blockIn    block.In
	// authorizer is the one reveal gate; connections, variables and kept values share its grace
	// window.
	authorizer *localauth.Authorizer
	// prompts is the store of the user's prompt texts, which the block is sent.
	promptStore *llmprompts.Store
	dbSource    *oplog.DbSource // database ops of the block
	blockOps    opsDoor
	dbTeardown  func()

	reopen           func()
	appFocused       atomic.Pointer[func() bool]
	detachMetrics    func()
	detachOpLog      func()
	detachApprovals  func()
	detachGitCred    func()
	stopAgentContext func()
	stopAgentConfig  func()
	stopUserEnv      func()
	detachMobile     func()
	beforeFlushOnce  func()
	teardownOnce     func()
	beforeTeardown   []func()
}

// emitScriptRun pushes a script run change to windows, notifications and the task state files.
func (w *Wired) emitScriptRun(emitter appevent.Emitter) func(scriptruns.Run) {
	return func(r scriptruns.Run) {
		emitter.Emit(bridge.ChannelScriptRunsChanged, r)
		w.AgentNotify.HandleScriptRun(r)
		if w.AdeBoard != nil {
			w.AdeBoard.ScriptRunsChanged()
		}
	}
}

// Build wires every service; only a Studio settings read failure errors, which main treats as
// fatal.
func Build(opts Options) (*Wired, error) {
	repositories := opts.Repos
	w := &Wired{Repos: repositories}
	registry := opts.Providers
	if registry == nil {
		registry = providers.New()
	}
	w.Agents = agentSelector(registry, repositories.Settings)
	w.AgentSvc = &bridge.AgentService{Service: &agentsvc.Service{Agents: w.Agents}}
	repositories.CustomScripts.Agents = registry
	if opts.Cipher == nil {
		opts.Cipher = secrets.New()
	}
	if opts.UserEnv == nil {
		opts.UserEnv = loginshell.NewUserEnv(loginshell.UserEnvOptions{Probe: true})
	}
	opts.UserEnv.Start()
	w.stopUserEnv = opts.UserEnv.Stop
	repositories.CustomScripts.Secrets = secrets.NewStore(repositories.CustomScripts.DB, opts.Cipher)

	credentialRelay := gitcred.New()
	w.Windows = shell.NewWindowRegistry()
	w.SetAppFocused(w.Windows.AnyFocused)
	hosts := opts.GitHosts
	if hosts == nil {
		hosts = githostproviders.New(github.Options{}, azure.New(azure.Options{}))
	}
	w.RepoConfig = wireRepoConfig(repositories, hosts)
	git := wireGit(repositories, opts.UserEnv, opts.Locator, hosts, opts.ChangeRequestSync, w.RepoConfig)
	w.Git, w.CredentialRelay = git, credentialRelay

	// The tap feeds window-wide events to the phone event hub, which drops unlisted ones.
	mobileHub := mobileweb.NewHub()
	emitter := appevent.NewTap(opts.Emitter, mobileHub.Publish)
	promptStore := llmprompts.NewStore(promptsPath(config.KiraSpaceHome()))
	deps := appcore.Deps{Repos: repositories, Home: config.KiraSpaceHome(), Events: emitter, GitRegistry: git.registry}
	w.promptStore = promptStore
	events := bridge.NewEvents(emitter)
	w.Emitter, w.Deps, w.Events = emitter, deps, events
	var promptWindows prompts.Windows = w.Windows
	if opts.WindowFocus != nil {
		promptWindows = focusWindows{WindowRegistry: w.Windows, focus: opts.WindowFocus}
	}
	promptDeps := prompts.Deps{
		Windows: promptWindows, App: "Space", Reopen: w.reopenWindow,
		Emit: func(l []prompts.Routed) { emitter.Emit(bridge.ChannelPromptsChanged, l) },
		Reveal: func(key, id string) {
			emitter.EmitTo(key, bridge.ChannelPromptsReveal, bridge.PromptRevealEvent{ID: id})
		},
		Enabled: func() bool {
			s, err := repositories.Settings.GetAll()
			return err != nil || s.Advanced.NotifyPrompts
		},
		// A read error raises: showing the approval is harmless.
		RaiseOnOpen: func(k prompts.Kind) bool {
			if k != prompts.KindApproval {
				return false
			}
			s, err := repositories.Settings.GetAll()
			return err != nil || s.DbMcp.FocusOnApproval
		},
	}
	if opts.Clock != nil {
		promptDeps.Now = opts.Clock.Now
	}
	w.Prompts = prompts.New(promptDeps)
	w.Windows.OnChange = func() {
		w.Prompts.Reroute()
		events.Broadcast(bridge.ChannelWindowsChanged)
	}
	credentialRelay.Prompts = w.Prompts
	w.PromptsSvc = &bridge.PromptsService{Bound: &prompts.Bound{R: w.Prompts}}
	w.Approvals = approvals.New(w.Prompts)
	w.ApprovalsSvc = &bridge.ApprovalsService{Service: &approvals.Service{Q: w.Approvals}}
	w.detachApprovals = events.AttachApprovals(w.Approvals)
	w.LlmPromptsSvc = &bridge.LlmPromptsService{Bound: &llmprompts.Bound{
		Store: promptStore,
		Changed: func(rev uint64) {
			w.pushPromptTexts()
			emitter.Emit(bridge.ChannelLlmPromptsChanged, bridge.LlmPromptsChangedEvent{Revision: rev})
		},
	}}
	w.detachOpLog = events.AttachOpLog(git.opLog)
	if err := w.wireBlock(&deps, opts); err != nil {
		// No Wired goes out to tear down, and the probe's shell would outlive the process.
		w.stopUserEnv()
		return nil, err
	}
	w.Deps = deps

	updateChecker := opts.UpdateChecker
	if updateChecker == nil {
		updateChecker = appupdate.NewChecker(appupdate.Space.Name, buildinfo.Version)
	}
	updateInstaller := appupdate.NewInstaller(appupdate.Space, buildinfo.Version, opts.UpdateWaitPID)
	w.UpdateInstall = updateInstaller

	w.CodeWorkspace = &bridge.CodeWorkspaceService{
		Deps: deps, Discovery: git.discovery, Runner: git.runner, Registry: codeworkspace.NewRegistry(),
		OnReposChanged: func() {
			if w.AdeBoard != nil {
				w.AdeBoard.ReposChanged()
			}
			bridge.AdeTaskReposChanged(events)
			w.ConfigSync.RefreshAsync()
		},
	}
	w.OpenedFiles = openedfiles.New(repositories.CodeRepos)
	w.OpenedFiles.Events = emitter
	w.OpenedFilesSvc = &bridge.OpenedFilesService{Files: w.OpenedFiles}
	handlersRegistry := opts.FileHandlers
	if handlersRegistry == nil {
		handlersRegistry = filehandlers.Unsupported{}
	}
	w.FileHandlersSvc = &bridge.FileHandlersService{Handlers: &filehandlers.Service{
		Registry: handlersRegistry, Previous: repositories.FileHandlerPrevious,
	}}
	w.GitCredential = &bridge.GitCredentialService{Deps: deps, Relay: credentialRelay}
	w.GitWindows = bridge.NewGitWindows(git.router, credentialRelay, emitter)
	w.GitSvc = bridge.NewGitService(w.GitWindows)
	w.detachGitCred = bridge.AttachGitCredentialPush(w.GitCredential)
	w.GitHost = &bridge.GitHostService{Deps: deps, Browser: opts.Browser}
	w.Capture = &bridge.CaptureService{Deps: deps, Windows: repositories.Windows}
	w.Link = &bridge.LinkService{Browser: opts.Browser}
	w.Settings = &bridge.SettingsService{Deps: deps, Saved: w.blockSettingsSaved}
	w.Layout = &bridge.LayoutService{Deps: deps}
	w.Tabs = &bridge.TabsService{Deps: deps}
	// terminalRegistry is shared by the terminal service and ADE tracker: one live-session set and
	// PTYs.
	terminalRegistry := terminal.NewRegistry()
	w.TermRegistry = terminalRegistry
	w.OpenedFilesSvc.Cwd = terminalRegistry.Cwd
	w.AgentNotify = agentnotify.New(agentnotify.Deps{
		Prefs: notifyPrefs(repositories), Describe: w.describeAgent, TaskTitle: w.taskTitle, Reveal: w.revealNote,
		AgentLabel: func() string { return w.Agents.Active().Label() },
		Alive:      func(key string) bool { return slices.Contains(w.Windows.Keys(), key) },
		AppFocused: func() bool { return (*w.appFocused.Load())() },
	})
	w.AgentNotifySvc = &bridge.AgentNotifyService{N: w.AgentNotify}
	w.AgentUsage = agentusage.New(agentusage.Deps{
		Enabled: usageEnabled(repositories), Path: filepath.Join(config.KiraSpaceHome(), "agent-usage.json"),
		OnChange: func() { bridge.AgentUsageChanged(emitter, w.AgentUsage.Get()) },
	})
	w.AgentUsageSvc = &bridge.AgentUsageService{U: w.AgentUsage}
	w.AgentContext = agentctx.New(agentctx.Options{
		Dir: configfs.ModuleDir(deps.Home, agentctx.Folder), SnapshotDir: filepath.Join(deps.Home, "agent-context"),
		Projection: configfs.TableProjection{DB: repositories.CustomScripts.DB, Folder: agentctx.Folder}, App: "Space",
		KeepsOnResume: func() []string { return keepsContextOnResume(registry) },
	})
	w.AgentContext.View() // follows the file into the DB projection
	stopContextWatch := w.wireAgentSettings(registry, repositories, deps.Home, opts.Cipher, events)
	w.stopAgentContext = stopContextWatch
	w.wireConfigSync(git, repositories, deps.Home, emitter, opts.ConfigSyncWrite)
	w.AgentContextSvc = &bridge.AgentContextService{Service: &agentctx.Service{Store: w.AgentContext}}
	w.AgentSettingsSvc = &bridge.AgentSettingsService{Service: &agentcfg.Service{Store: w.AgentSettings}}
	w.RepoConfigSvc = &bridge.RepoConfigService{Service: &repocfg.Service{Store: w.RepoConfig, CodeRepos: codeRepoIDs(repositories)}}
	w.AgentPort = agentport.New(agentport.Options{Settings: w.AgentSettings, Context: w.AgentContext, Secrets: w.AgentSecrets, Providers: registry})
	w.AgentPortSvc = &bridge.AgentPortService{Svc: w.AgentPort}
	adeTracker, agentHooks := wireTracker(repositories, terminalRegistry, emitter, events, opts.TrackerGrace, w.AgentNotify, w.AgentUsage, w.Agents, w.AgentContext.ContextFile, hookDir(opts.Runner))
	w.Tracker, w.AgentHooks = adeTracker, agentHooks

	termBroker := wireTermBroker(adeTracker, terminalRegistry, emitter)
	w.TermBroker = termBroker
	w.wireAgentRunner(opts.Runner, repositories, terminalRegistry, adeTracker, agentHooks, w.Agents, emitter, termBroker, git)
	hermetic := func() bool {
		settings, err := repositories.Settings.GetAll()
		return err != nil || settings.Agent.Hermetic
	}
	runs := &scriptruns.Service{
		Runs: repositories.ScriptRuns, Scripts: repositories.CustomScripts, Registry: terminalRegistry, Home: deps.Home, App: "Space",
		Emit:         w.emitScriptRun(emitter),
		EmitLog:      func(p scriptruns.LogPush) { emitter.Emit(bridge.ChannelScriptRunLog, p) },
		SmartTimeout: opts.SmartTimeout, ScheduleTimeout: opts.ScheduleTimeout, Prompts: w.Prompts, LlmPrompts: promptStore,
		Agent: w.Agents, ContextFile: w.AgentContext.ContextFile, AgentConfig: w.agentConfig(),
		Hermetic:    hermetic,
		Servers:     agentcfg.ServerSource{Store: w.AgentSettings, Hermetic: hermetic},
		Environment: w.runEnv,
	}
	if opts.Clock != nil {
		runs.Now = opts.Clock.Now
	}
	sandbox := opts.Sandbox
	if sandbox == nil {
		sandbox = agentsandbox.System()
	}
	if w.AgentFleet != nil {
		runs.Runner, runs.Masks, runs.GrantStore = w.AgentFleet.Local, repositories.CustomScripts.Secrets, repositories.RunnerGrants
	}
	w.runs = runs
	kept := w.reattachScripts(runs, terminalRegistry, emitter)
	adopted := runs.AdoptHeld(context.Background())
	if err := runs.Recover(append(kept, adopted...)...); err != nil {
		slog.Warn("recover script runs", "scope", "startup", "err", err)
	}
	w.CustomScripts = &bridge.CustomScriptsService{}
	w.ScriptRuns = &bridge.ScriptRunsService{Runs: &scriptruns.Bound{Svc: runs}}
	w.Terminal = &bridge.TerminalService{BoundService: &terminal.BoundService{
		Emit: emitter, Registry: terminalRegistry, ComposeAgent: adeTracker.Compose, AbortAgent: adeTracker.Abort, AgentStarted: adeTracker.OnAgentStarted, AgentExited: adeTracker.OnAgentExit,
		OnInput: adeTracker.NoteInput,
		Arbiter: termBroker, Scripts: runs, Agent: w.Agents,
		InHost: inHost(adeTracker, repositories),
	}}
	// Keep-awake counts live Claude Code sessions against agent.keepAwakeWithAgents.
	// agent.keepAwakeWithAgents.
	w.KeepAwakeCtl = keepawake.New(opts.KeepAwakeDriver)
	w.KeepAwake = &bridge.KeepAwakeService{
		Emit: emitter, Toggle: &keepawake.Toggle{Ctl: w.KeepAwakeCtl},
		AgentCount: func() int { return len(terminalRegistry.AgentSessions()) },
		Settings:   repositories.Settings.GetAll,
	}
	w.Settings.OnChanged = func(m model.Settings) {
		bridge.KeepAwakeRecompute(w.KeepAwake)
		bridge.CaptureApply(w.Capture, m.Capture)
	}
	proofSvc := w.wireDbServices(opts)
	// Archive closes a task's review and Files windows through the registry.
	w.AdeBoard = wireAdeTask(repositories, events, git, adeTracker, adeCloseTerminal(terminalRegistry),
		func(key string) bool {
			// Through the bound hook, so a shell overriding CloseWindow sees archive closes too.
			if w.AdeTask != nil && w.AdeTask.CloseWindow != nil {
				return w.AdeTask.CloseWindow(key)
			}
			return w.Windows.Close(key)
		}, credentialRelay, w.KeepAwake, w.AgentNotify, w.AgentUsage, opts.TaskRequestWait, opts.TaskNow, opts.CRWatch, runs, w.Agents, w.Prompts, w.Approvals, w.RepoConfig, proofSvc, w.DbMcpSessions, w.runnerMCP(), w.adeHosts(), func() { w.ConfigSync.RefreshAsync() }, sandbox)
	runs.ADE = w.AdeBoard
	// StartAdopted empties the queue, so the ids are read first.
	adoptedRuns := runs.AdoptedIDs()
	runs.StartAdopted()
	// Every sealed mask nothing follows now belongs to a run that ended without the app.
	runs.PruneMasks(append(adoptedRuns, w.AdeBoard.AdoptedSetupMasks()...))
	w.execGit.Bind(w.AdeBoard.GitExec())
	// A native close never unmounts the Files window, so the board releases its file sessions.
	w.OnWindowClosing = append(w.OnWindowClosing, w.AdeBoard.ForgetFilesWindow)
	// A closed window drops the tab and terminal holds waiting for it.
	w.Tabs.Terminals = bridge.TabTerminals{Reown: terminalRegistry.Reown}
	w.OnWindowClosing = append(w.OnWindowClosing,
		func(key string) { bridge.ForgetTabWindow(w.Tabs, key) }, terminalRegistry.ForgetMoves)
	w.watchRepoConfig(events)
	w.sched = &scriptruns.Scheduler{Svc: runs, Clock: opts.Clock}
	loader, err := scripts.NewLoader(scripts.LoaderOptions{
		Repo: repositories.CustomScripts, Dir: configfs.ModuleDir(deps.Home, scripts.Folder), Home: deps.Home, App: "Space", SpaceKeys: true,
		Emit:     func(snapshot scripts.Snapshot) { bridge.PublishCustomScripts(emitter, snapshot) },
		OnChange: w.sched.Reload,
	})
	if err != nil {
		panic(fmt.Sprintf("appwire: runs loader (static schema): %v", err))
	}
	w.runLoader = loader
	loader.Start()
	w.sched.Start()
	w.ConfigSync.Start()
	w.ReviewAgents = &bridge.ReviewAgents{Registry: terminalRegistry, Emit: emitter, Session: w.AdeBoard.TUISession}
	w.BeforeClose = append(w.BeforeClose, w.ReviewAgents.Closing)
	w.AdeTask = &bridge.AdeTaskService{Engine: w.AdeBoard, Registry: terminalRegistry, Emit: emitter, Hosts: git.registry.Hosts.Registry, Agents: w.ReviewAgents, Revealer: opts.TaskRevealer, Editor: opts.Editor}
	w.Capture.Tasks = w.AdeTask
	w.SessionRestore = &bridge.SessionRestoreService{Svc: sessionrestore.New(runs, sessionrestore.DockerOf(w.Docker.BoundService), w.AdeBoard,
		sessionrestore.Options{OfferWindow: opts.SessionRestoreWindow, MapError: bridge.AdeAgentRestoreError})}
	w.Proof.Folder = w.AdeBoard.TaskFolder
	// OnChange fires on every session register and removal, for Reconcile and the live count.
	terminalRegistry.OnChange = func() {
		adeTracker.Reconcile()
		bridge.AgentSessionsChanged(emitter, terminalRegistry)
		bridge.KeepAwakeRecompute(w.KeepAwake)
	}
	bridge.KeepAwakeRecompute(w.KeepAwake)

	w.WindowsSvc = &bridge.WindowsService{Service: &windowsvc.Service{Windows: deps.Repos.Windows}}

	w.Metrics = metrics.NewAppTicker("Kira Space", procroots.Agents.Roots, procroots.Scripts.Roots)
	w.Metrics.Start()
	w.detachMetrics = events.AttachMetrics(w.Metrics)

	w.AdeTask.FocusWindow = w.Windows.Focus
	w.CloseFlush = shell.NewCloseFlushCoordinator(events)

	mobileNow := opts.MobileNow
	if mobileNow == nil {
		mobileNow = time.Now
	}
	windowLaunches := &bridge.WindowLaunches{Emit: emitter, Window: w.Windows.MainKey}
	w.AdeBoard.SetLaunchOpener(windowLaunches.OpenBackground)
	w.Mobile = bridge.NewMobileAccessService(&bridge.MobileAccessService{
		Deps: deps, Reader: w.AdeTask, Hub: mobileHub, Broker: mobileweb.NewBroker(mobileNow, w.Prompts), Assets: opts.MobileAssets,
		AgentSessions: func() any { return w.Terminal.AgentSessions() },
		AgentInfo: func() any {
			info, _ := w.AgentSvc.Info()
			return info
		},
		ScriptRuns: func(_ context.Context, limit int) ([]any, error) {
			runs, err := w.ScriptRuns.List(scriptruns.ListArgs{Limit: limit})
			if err != nil {
				return nil, err
			}
			out := make([]any, len(runs))
			for i, r := range runs {
				out[i] = r
			}
			return out, nil
		},
		Computer:  phoneComputer(w),
		Approvals: w.Approvals,
		Writer:    &bridge.MobileWriter{Svc: w.AdeTask, Launches: windowLaunches},
		Launches:  windowLaunches,
		Terminals: termBroker,
		Detect:    opts.MobileDetect, Find: opts.MobileFind, Poll: opts.MobilePoll,
		IsLAN: opts.MobileIsLAN, Now: opts.MobileNow,
	})
	w.detachMobile = bridge.AttachMobilePush(w.Mobile)

	w.beforeFlushOnce = sync.OnceFunc(func() {
		// The ticker stops before the flush wait rather than after it.
		w.Metrics.Stop()
		w.Windows.DetachAll()
	})
	w.teardownOnce = sync.OnceFunc(func() { w.teardown(opts.DB) })
	w.Quitter = shell.NewQuitter(events, w.beforeFlushOnce, w.teardownOnce, 2*time.Second, w.Windows.Keys)

	w.Files = &bridge.FilesService{Dialogs: opts.Dialogs}
	w.CustomScripts.Scripts = &scripts.Service{Loader: loader}
	w.Ops = &bridge.OpsService{Log: git.opLog, Canceller: w.Router}
	w.wireWork(terminalRegistry, runs)
	w.wireHostsSvc(repositories)
	w.Quitter.SetGate(prompts.QuitGate{R: w.Prompts, LiveFn: func() int { return w.Work.Known().Total() + w.CloseFlush.Unsaved() }})
	w.Lifecycle = &bridge.LifecycleService{Flusher: w.Quitter, WindowFlusher: w.CloseFlush, Quit: w.Quitter, Live: w.quitStatus, Work: w.Work, Unsaved: w.CloseFlush}
	w.Update = &bridge.UpdateService{Checker: updateChecker, Installer: updateInstaller, Quit: w.Quitter.RequestQuit}
	return w, nil
}

// BindShell points the window-manager seams at the shell, which exists only after Build.
func (w *Wired) BindShell(h ShellHooks) {
	closeWindow, focusWindow, setTitle := h.CloseWindow, h.FocusWindow, h.SetWindowTitle
	if closeWindow == nil {
		closeWindow = w.Windows.Close
	}
	// A programmatic close is explicit: it never waits on a window's unsaved-files prompt.
	shellClose := closeWindow
	closeWindow = func(key string) bool {
		w.CloseFlush.Release(key)
		return shellClose(key)
	}
	w.Lifecycle.CloseWindow = closeWindow
	if focusWindow == nil {
		focusWindow = w.Windows.Focus
	}
	if setTitle == nil {
		setTitle = func(key, title string) { w.Windows.SetTitle(key, title) }
	}
	if h.AppFocused != nil {
		w.SetAppFocused(h.AppFocused)
	}
	live := h.WindowLive
	if live == nil {
		live = w.Windows.Has
	}
	w.ReviewAgents.WindowLive = live
	w.AdeTask.OpenWindow = h.OpenWindow
	w.AdeTask.CloseWindow = closeWindow
	w.AdeTask.FocusWindow = focusWindow
	w.AdeTask.SetWindowTitle = setTitle
	w.WindowsSvc.OpenNewWindow = h.OpenNewWindow
	w.OpenedFiles.OpenWindow = h.OpenNewWindowKeyed
	w.OpenedFiles.FocusWindow = focusWindow
	w.OpenedFiles.SetWindowTitle = setTitle
	w.ConfigSyncSvc.Review.OpenWindow = h.OpenNewWindowKeyed
	w.ConfigSyncSvc.Review.FocusWindow = focusWindow
	w.ConfigSyncSvc.Review.CloseWindow = closeWindow
	w.ConfigSyncSvc.Review.SetWindowTitle = setTitle
	w.bindCapture(h, closeWindow, focusWindow)
	geometry := h.WindowGeometry
	if geometry == nil {
		geometry = w.Windows.Geometry
	}
	w.Tabs.Windows = bridge.TabWindows{
		Geometry: geometry, Open: h.OpenTornWindow, Focus: focusWindow, Close: closeWindow,
		Positions: func() bool { return shell.WindowPositionsKnown(h.Wayland) },
	}
}

// bindCapture points capture at the shell and registers the hotkey from stored settings.
func (w *Wired) bindCapture(h ShellHooks, closeWindow, focusWindow func(string) bool) {
	if h.Shortcuts == nil {
		return
	}
	w.Capture.OpenPopup = h.OpenPopup
	w.Capture.Clipboard = h.Clipboard
	w.Capture.FocusWindow = focusWindow
	w.Capture.CloseWindow = closeWindow
	w.Capture.Shortcuts = h.Shortcuts
	w.Capture.Binding = shell.NewHotkeyBinding(h.Shortcuts, h.Wayland)
	s, err := w.Repos.Settings.GetAll()
	if err != nil {
		slog.Warn("capture: read settings", "scope", "capture", "err", err)
		return
	}
	bridge.CaptureApply(w.Capture, s.Capture)
}

// SetAppFocused swaps the any-window-focused probe; atomic as hook events read it concurrently.
func (w *Wired) SetAppFocused(fn func() bool) { w.appFocused.Store(&fn) }

// SetReopen sets what a notification click runs when no window is open.
func (w *Wired) SetReopen(fn func()) { w.reopen = fn }

// OnTeardown runs fn before anything closes, on whichever path quits. Call it before serving.
func (w *Wired) OnTeardown(fn func()) { w.beforeTeardown = append(w.beforeTeardown, fn) }

func (w *Wired) reopenWindow() {
	if w.reopen != nil {
		w.reopen()
	}
}

// StartMobile starts the phone server if settings enable it; call after the shell.
func (w *Wired) StartMobile() { bridge.StartMobileIfEnabled(w.Mobile) }

// Bound returns Space's then Studio's services, merged ones once.
func (w *Wired) Bound() []any {
	return []any{
		w.GitCredential,
		w.CodeWorkspace, w.GitHost, w.Link,
		w.Files, w.Settings, w.Layout,
		w.Tabs, w.CustomScripts, w.ScriptRuns, w.SessionRestore, w.Terminal,
		w.AdeTask, w.Ops, w.Lifecycle, w.WorkSvc, w.HostsSvc,
		w.KeepAwake, w.Mobile, w.WindowsSvc, w.Update,
		w.AgentNotifySvc, w.AgentUsageSvc,
		w.PromptsSvc, w.ApprovalsSvc, w.PreparedSvc, w.LlmPromptsSvc, w.AgentSvc, w.OpenedFilesSvc, w.ConfigSyncSvc,
		w.FileHandlersSvc, w.Capture, w.AgentContextSvc, w.AgentSettingsSvc, w.AgentPortSvc, w.RepoConfigSvc, w.GitSvc,
		w.App, w.Connections,
		w.MaskRules, w.Tree, w.Console,
		w.Filters, w.Queries, w.Schema,
		w.Http, w.Grpc,
		w.Collections, w.Variables, w.ApiConfig, w.VariablesEdit, w.Environments,
		w.ConnectionConfig, w.ResponseHistory, w.GrpcHistory,
		w.DataGrip, w.DbMcp, w.Docker,
		w.Proof, w.KeptVars,
	}
}

// BeforeFlush stops the metrics ticker and detaches window listeners.
func (w *Wired) BeforeFlush() { w.beforeFlushOnce() }

func (w *Wired) Teardown() { w.teardownOnce() }

// stopRunnersBudget bounds the runners' stop at a quit that stops all work.
const stopRunnersBudget = 10 * time.Second

func (w *Wired) teardown(db io.Closer) {
	for _, fn := range w.beforeTeardown {
		fn()
	}
	// Before anything closes: what fails from here on is the quit, not a fault to report.
	w.AdeBoard.MarkQuit()
	// A Cmd+Q mid-download aborts the install, so no orphan later swaps a bundle the user quit
	// from.
	w.UpdateInstall.Cancel()
	// Before anything that waits for a child's environment.
	w.stopUserEnv()
	if w.dbTeardown != nil {
		w.dbTeardown()
	}
	w.stopAgentContext()
	w.RepoConfig.Close()
	w.OpenedFiles.Close()
	w.ConfigSync.Stop()
	w.detachMetrics()
	w.detachOpLog()
	w.detachApprovals()
	// Close the assertion early to shrink the quit-to-caffeinate-dead window.
	w.KeepAwakeCtl.Close()
	// terminal.ShutdownBound runs first so every PTY exit fires Registry.OnChange while the DB is
	// open; shutdownTracker then flushes in-memory last-active times.
	// Stop all (the popup's choice) ends the runner's agents instead of detaching them: no record
	// detaches, so a busy one is restored as it was before the runner.
	stopAll := w.Work.QuitStops()
	if stopAll && w.AgentFleet != nil {
		w.AgentFleet.SetStopping()
	}
	w.Tracker.MarkQuit() // mark open before PTY exits stop rows
	w.runs.BeginQuit(stopAll)
	terminal.ShutdownBound(w.Terminal.BoundService)
	if stopAll {
		// The board ends first, so a run the runner kills leaves its row running for the next start
		// to settle; then every session left on a runner (local and Docker hosts) ends.
		w.AdeBoard.BeginQuit()
		// Every script run records its quit before the runner kills its child.
		w.runs.Close()
		ctx, cancel := context.WithTimeout(context.Background(), stopRunnersBudget)
		w.Work.StopRunners(ctx)
		cancel()
	}
	// Before any runner link closes: a run that sees its link close under a live board settles as
	// lost, so the quit must reach the board first.
	w.AdeBoard.BeginQuit()
	if w.HostsMgr != nil {
		w.HostsMgr.Close()
	}
	if w.HostPlace != nil {
		_ = w.HostPlace.Close()
	}
	if w.AgentFleet != nil {
		w.AgentFleet.Close()
	}
	w.sched.Close()
	w.runLoader.Close()
	w.runs.Close()
	shutdownTracker(w.Tracker, w.AgentHooks)
	w.AdeBoard.Close()
	w.closeAgentSettings()
	w.detachGitCred()
	// Before DB close: end open streams, abort parked pairing requests.
	bridge.StopMobile(w.Mobile)
	w.detachMobile()
	w.Git.registry.Close()
	w.Git.opLog.Close()
	if w.Git.askpassBroker != nil {
		if err := w.Git.askpassBroker.Close(); err != nil {
			slog.Warn("close askpass broker", "scope", "shutdown", "err", err)
		}
	}
	// Stop codeworkspace Sessions before repos close: a search reads settings via Deps.Repos.
	// Deps.Repos.
	w.CodeWorkspace.Shutdown()
	if err := w.Repos.Close(); err != nil {
		slog.Warn("close repos", "scope", "shutdown", "err", err)
	}
	if err := db.Close(); err != nil {
		slog.Warn("close db", "scope", "shutdown", "err", err)
	}
}

// keepsContextOnResume lists providers whose resumed conversation keeps its agent context.
// its recorded agent context.
func keepsContextOnResume(r *harness.Registry) []string {
	var out []string
	for _, id := range r.IDs() {
		if p, ok := r.Get(id); ok && harness.KeepsContextOnResume(p) {
			out = append(out, p.ProductLabel())
		}
	}
	return out
}

// wireAgentSettings builds the settings store and watches AGENTS.md, returning the stop; failure
// leaves settings off with a warning.
func (w *Wired) wireAgentSettings(registry *harness.Registry, repositories *repos.Repos, home string, cipher *secrets.Cipher, events *bridge.Events) func() {
	w.AgentSecrets = agentcfg.NewSecrets(repositories.CustomScripts.DB, cipher)
	store, err := agentcfg.New(agentcfg.Options{
		Dir: configfs.ModuleDir(home, agentctx.Folder), Providers: registry, Secrets: w.AgentSecrets, App: "Space",
		Projection: configfs.TableProjection{DB: repositories.CustomScripts.DB, Folder: agentctx.Folder},
		Hermetic: func() bool {
			settings, err := repositories.Settings.GetAll()
			return err != nil || settings.Agent.Hermetic
		},
	})
	if err != nil {
		slog.Warn("agent settings: build", "scope", "startup", "err", err)
		return w.watchAgentContext(events)
	}
	w.AgentSettings = store
	if err := store.Sweep(adeRunsDir(home), filepath.Join(home, "automations-mcp")); err != nil {
		slog.Warn("agent settings: sweep", "scope", "startup", "err", err)
	}
	store.View() // follows the file into the DB projection
	if err := store.WriteDocs(w.AgentContext.DocModel()); err != nil {
		slog.Warn("agent settings: write docs", "scope", "startup", "err", err)
	}
	stopSettings, err := store.Watch(func() {
		store.View()
		bridge.AgentSettingsChanged(events)
	})
	if err != nil {
		slog.Warn("agent settings: watch", "scope", "startup", "err", err)
		stopSettings = func() {}
	}
	w.stopAgentConfig = stopSettings
	return w.watchAgentContext(events)
}

func (w *Wired) watchAgentContext(events *bridge.Events) func() {
	stop, err := w.AgentContext.Watch(func() {
		w.AgentContext.View()
		bridge.AgentContextChanged(events)
	})
	if err != nil {
		slog.Warn("agent context: watch", "scope", "startup", "err", err)
		return func() {}
	}
	return stop
}

// agentConfig prepares agent settings at launch; nil when the store did not build.
func (w *Wired) agentConfig() agentcfg.PrepareFunc {
	if w.AgentSettings == nil {
		return nil
	}
	return w.AgentSettings.Prepare
}

func (w *Wired) closeAgentSettings() {
	if w.AgentPort != nil {
		_ = w.AgentPort.Close()
	}
	if w.stopAgentConfig != nil {
		w.stopAgentConfig()
	}
	if w.AgentSettings != nil {
		_ = w.AgentSettings.Close()
	}
}

// codeRepoIDs maps each registered repo's repo id to its code repo id.
func codeRepoIDs(repositories *repos.Repos) func() map[string]string {
	return func() map[string]string {
		out := map[string]string{}
		recs, err := repositories.CodeRepos.List()
		if err != nil {
			slog.Warn("repo config: list code repos", "scope", "config", "err", err)
			return out
		}
		for _, r := range recs {
			out[repocfg.Key(r.RepoID)] = r.ID
		}
		return out
	}
}

// phoneComputer is the phone's computer summary: Docker counts, null when the module is off.
func phoneComputer(w *Wired) func(context.Context) (mobileweb.Computer, error) {
	return func(context.Context) (mobileweb.Computer, error) {
		if w.Docker == nil {
			return mobileweb.Computer{}, nil
		}
		st := w.Docker.Status(docker.StatusArgs{})
		d := &mobileweb.DockerSummary{State: st.State, Reason: st.Reason}
		if e := st.Engine; e != nil {
			d.Running, d.Stopped, d.Total = e.Running, e.Stopped, e.Containers
		}
		return mobileweb.Computer{Docker: d}, nil
	}
}
