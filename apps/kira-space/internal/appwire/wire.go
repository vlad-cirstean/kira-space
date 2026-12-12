package appwire

import (
	"context"
	"fmt"
	"io"
	"log/slog"
	"os"
	"path/filepath"
	"reflect"
	"strings"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/ade"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adeflow"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/agentnotify"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/agentusage"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/buildinfo"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/cliprobe"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/config"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/configsync"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitaskpass"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitcred"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/githost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitrpc"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/hosts/hostgit"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/livework"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/mobileterm"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/repocfg"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/appevent"
	"github.com/kirathecat/kira-studio/internal/approvals"
	"github.com/kirathecat/kira-studio/internal/configfs"
	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/llmprompts"
	"github.com/kirathecat/kira-studio/internal/loginshell"
	"github.com/kirathecat/kira-studio/internal/prompts"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
	"github.com/kirathecat/kira-studio/internal/scriptruns"
	"github.com/kirathecat/kira-studio/internal/shell"
	"github.com/kirathecat/kira-studio/internal/terminal"
)

// RunArgvShim runs the askpass and gitbridge (git's ext:: helper for host tasks) subcommands
// before anything Wails-related, so they never start a window.
func RunArgvShim(args []string) (code int, ok bool) {
	if len(args) < 2 {
		return 0, false
	}
	switch args[1] {
	case "askpass":
		return gitaskpass.RunHelper(args[2:], os.Environ(), os.Stdout), true
	case "gitbridge":
		return hostgit.RunBridgeShim(args[2:], os.Environ(), os.Stdin, os.Stdout, os.Stderr), true
	case "memory-mcp", "memory-ingest", "memory-embed", "memory-check":
		return retiredMemoryCommand(args[1], os.Stderr), true
	}
	return 0, false
}

// retiredMemoryCommand answers subcommands v0.3.18 wrote into user config; memory-check exits 0 so
// a stale hook never blocks a commit. Drop at v0.4.0.
func retiredMemoryCommand(word string, stderr io.Writer) int {
	fmt.Fprintf(stderr, "kira-space: `%s` was removed in v0.3.19. Remove the kira-space memory-mcp entry from the agent CLI MCP config and the memory-check line from the repo pre-commit hook.\n", word)
	if word == "memory-check" {
		return 0
	}
	return 1
}

// gitWired is wireGit's result.
type gitWired struct {
	runner        gitclient.Runner
	discovery     *gitclient.Discovery
	registry      *gitsession.Registry
	askpassBroker *gitaskpass.Broker
	router        *gitrpc.Router
	opLog         *oplog.Log
}

// Registry is the shared git session registry; flow tests acquire repo entries through it.
func (g gitWired) Registry() *gitsession.Registry { return g.registry }

// wireTracker starts the ade.Tracker and hooks hub before any window exists, so Compose never sees
// an unset hooks func.
func wireTracker(
	repositories *repos.Repos, registry *terminal.Registry, emitter appevent.Emitter, events *bridge.Events,
	grace time.Duration, notifier *agentnotify.Notifier, usage *agentusage.Service, agents harness.Selector,
	contextFile func() (string, error), hookDir string,
) (*ade.Tracker, *harness.Hooks) {
	tracker := ade.NewTracker(ade.TrackerDeps{
		Agent: agents, ContextFile: contextFile, Store: repositories.AdeSessions, LiveAgents: registry.AgentSessions,
		WriteTerminal: registry.Write, Now: time.Now, Grace: grace,
		OnChange: func() { bridge.AdeTaskSessionsChanged(events) },
	})

	// Hooks are always on: a start failure is logged, never fatal; sessions still track without
	// activity icons.
	hooks := harness.NewHooks(agents.Registry, harness.HookOptions{
		OnEvent: func(ev harness.AgentEvent) {
			tracker.HandleEvent(ev)
			bridge.EmitAgentEvent(emitter, ev)
			notifier.HandleEvent(ev)
		},
		StatusLine: usageEnabled(repositories), Dir: hookDir, Answer: tracker.Answer,
		OnStatusLine: func(_ string, rl harness.RateLimits) {
			var five, seven *agentusage.Window
			if rl.FiveHour != nil {
				five = agentusage.FromSession(rl.FiveHour.UsedPercent, rl.FiveHour.ResetsAt)
			}
			if rl.SevenDay != nil {
				seven = agentusage.FromSession(rl.SevenDay.UsedPercent, rl.SevenDay.ResetsAt)
			}
			usage.Ingest(agentusage.SourceSession, five, seven)
		},
	})
	if err := hooks.Start(); err != nil {
		slog.Warn("agent hooks: start", "scope", "ade", "err", err)
	}
	tracker.SetHooks(hooks.Compose)
	return tracker, hooks
}

// agentSessionCount feeds keep-awake: terminal agent tabs plus running headless ade sessions; a
// read failure counts terminals only.
func agentSessionCount(repositories *repos.Repos, registry *terminal.Registry) func() int {
	return func() int {
		n := len(registry.AgentSessions())
		headless, err := repositories.AdeSessions.CountRunningHeadless()
		if err != nil {
			slog.Warn("keep-awake: count ade sessions", "scope", "keepawake", "err", err)
			return n
		}
		n += headless
		return n
	}
}

// wireWork builds the live-work service over the in-process sources: agent terminals, ADE runs
// and script runs. The runner host adds its own source when it is wired.
func (w *Wired) wireWork(registry *terminal.Registry, runs *scriptruns.Service) {
	w.Work = livework.New(
		livework.Local{
			Kind: proto.TagAgent,
			IDs: func() []string {
				agents := registry.AgentSessions()
				ids := make([]string, 0, len(agents))
				for _, a := range agents {
					ids = append(ids, a.ID)
				}
				return ids
			},
			StopAll: func(context.Context) error {
				for _, a := range registry.AgentSessions() {
					registry.Close(a.ID)
				}
				return nil
			},
			Stop: func(_ context.Context, owners []string) error {
				for _, id := range owners {
					registry.Close(id)
				}
				return nil
			},
		},
		livework.Local{
			Kind: proto.TagRun, IDs: func() []string { return w.AdeBoard.LiveRunIDs() },
			StopAll: func(ctx context.Context) error { return w.AdeBoard.StopLiveRuns(ctx) },
			Stop:    func(ctx context.Context, owners []string) error { return w.AdeBoard.StopRuns(ctx, owners) },
		},
		livework.Local{Kind: proto.TagScript, IDs: runs.LiveIDs, StopAll: func(context.Context) error { return runs.StopAll() }},
	)
	if w.AgentFleet != nil {
		w.Work.AddRunners(w.AgentFleet)
	}
	w.WorkSvc = &bridge.WorkService{Work: w.Work, Prompts: w.Prompts}
}

// quitStatus is the popup's listing: what is live now, runners asked.
func (w *Wired) quitStatus() shell.QuitStatus {
	ctx, cancel := context.WithTimeout(context.Background(), 10*time.Second)
	defer cancel()
	sum, err := w.Work.Live(ctx, "")
	if err != nil {
		slog.Warn("quit: live work", "scope", "lifecycle", "err", err)
	}
	return shell.QuitStatus{Agents: sum.Agents, Runs: sum.Runs, Scripts: sum.Scripts, Other: sum.Other, Keepable: sum.Keepable, Unsaved: w.CloseFlush.Unsaved()}
}

// wireAdeTask builds the v2 task board engine with cached git discovery for merge-tree checks.
func wireAdeTask(
	repositories *repos.Repos, events *bridge.Events, git gitWired, tracker *ade.Tracker, closeTerminal func(string) error,
	closeWindow func(key string) bool, credentials *gitcred.Relay, keepAwake *bridge.KeepAwakeService,
	notifier *agentnotify.Notifier, usage *agentusage.Service, rebaseTimeout, taskRequestWait, callWait time.Duration, updates ade.UpdatesConfig, runs *scriptruns.Service,
	agents harness.Selector, promptSink prompts.Sink, approvalQueue *approvals.Queue, repoFiles *repocfg.Store,
	proofs ade.ProofLinks, dbMcp ade.DbMcpSessions, runner ade.RunnerHost, hostPlace ade.HostPlace, onReposChanged func(),
) *ade.TaskBoard {
	userHome, err := os.UserHomeDir()
	if err != nil {
		slog.Warn("ade: user home", "scope", "ade", "err", err)
	}
	gitPath := adeGitPathSetting(repositories)
	if git.registry.Review != nil {
		git.registry.Review.OnComments = func(repoID, branch string) {
			bridge.AdeTaskReviewChanged(events, adewire.ReviewEvent{GitRepoID: repoID, Branch: branch})
		}
	}
	board := ade.NewTaskBoard(ade.TaskBoardDeps{
		Agent:  agents,
		Proofs: proofs, DbMcp: dbMcp, DbAudit: repositories.DbAudit,
		AgentRunner: runner, Hosts: hostPlace, GrantStore: repositories.RunnerGrants, Masks: repositories.CustomScripts.Secrets,
		ContextFile: runs.ContextFile,
		AgentConfig: runs.AgentConfig, Servers: runs.Servers,
		Ops:     git.opLog,
		Prompts: runs.LlmPrompts, PromptSink: promptSink, Approvals: approvalQueue,
		Tasks: repositories.AdeTasks, Statuses: repositories.AdeStatuses, RepoConfig: repositories.AdeRepoConfig,
		CodeRepos: repositories.CodeRepos, GitRepoSettings: repoFiles.Settings, RepoFile: repoFile(repoFiles),
		Registry:  git.registry,
		GitStatus: func(ctx context.Context) gitclient.GitStatus { return git.discovery.Status(ctx, gitPath()) },
		Askpass:   git.askpassBroker,
		Workflows: &adeflow.Reader{Dir: configfs.ModuleDir(config.KiraSpaceHome(), adeflow.WorkflowsFolder), Store: configfs.TableProjection{DB: repositories.CustomScripts.DB, Folder: adeflow.WorkflowsFolder},
			Journal: filepath.Join(config.KiraSpaceHome(), "ade", "rename.json"),
			Steps:   &adeflow.StepLibrary{Dir: configfs.ModuleDir(config.KiraSpaceHome(), adeflow.StepsFolder), DB: repositories.CustomScripts.DB}},
		NamesMarker:  filepath.Join(config.KiraSpaceHome(), "ade", "names-v1.done"),
		BackupDir:    filepath.Join(config.KiraSpaceHome(), "backups", "readable-names"),
		KeepStem:     func(module, file string) bool { return configsync.HasBase(config.KiraSpaceHome(), module, file) },
		OnBoard:      func(ch adewire.BoardChangedEvent) { bridge.AdeTaskBoardChanged(events, ch) },
		OnUpdates:    func() { bridge.AdeTaskUpdatesChanged(events) },
		TrackedItems: repositories.AdeTrackedItems, Updates: updates,
		OnWorkflows: func() { bridge.AdeTaskWorkflowsChanged(events) },
		OnRepos:     func() { bridge.AdeTaskReposChanged(events); onReposChanged() },
		Facts:       repositories.AdeFacts,
		Runner:      git.runner,
		Credentials: credentials,
		Logs:        repositories.AdeLogs,
		Sessions:    repositories.AdeSessions,
		Sandbox:     runs.Sandbox, RunSandbox: repositories.AdeRunSandbox, SessionSandbox: repositories.AdeSessionSandbox,
		Tracker:       tracker,
		CloseTerminal: closeTerminal,
		Windows:       repositories.Windows, ReviewWindows: repositories.AdeReview,
		CloseWindow: closeWindow,
		OnRuns: func(ev adewire.RunsChangedEvent) {
			bridge.AdeTaskRunsChanged(events, ev)
			notifier.HandleRuns(ev.Runs)
		},
		OnLog:    func(ev adewire.LogEvent) { bridge.AdeTaskLogAppended(events, ev) },
		OnReview: func(ev adewire.ReviewEvent) { bridge.AdeTaskReviewChanged(events, ev) },
		OnRateLimits: func(rl harness.RateLimits) {
			var five, seven *agentusage.Window
			if rl.FiveHour != nil {
				five = agentusage.FromSession(rl.FiveHour.UsedPercent, rl.FiveHour.ResetsAt)
			}
			if rl.SevenDay != nil {
				seven = agentusage.FromSession(rl.SevenDay.UsedPercent, rl.SevenDay.ResetsAt)
			}
			usage.Ingest(agentusage.SourceRun, five, seven)
		},
		OnSessions: func() {
			bridge.AdeTaskSessionsChanged(events)
			bridge.KeepAwakeRecompute(keepAwake)
		},
		CustomScripts: runs.Scripts, ScriptsHome: runs.Home, Environment: runs.Environment,
		ScriptRuns:   runs.Runs,
		RepoServices: func(id string) []model.ScriptRef { return repoFiles.Repo(id).Services },
		AgentDir:     adeRunsDir(config.KiraSpaceHome()),
		TasksDir:     filepath.Join(config.KiraSpaceHome(), "ade", "tasks"),
		FilesDir:     filepath.Join(config.KiraSpaceHome(), "tasks"),
		TaskFiles:    repositories.TaskFiles,
		HeadlessSettingSources: func() string {
			settings, err := repositories.Settings.GetAll()
			if err != nil {
				return ""
			}
			return settings.Ade.HeadlessSettingSources
		},
		Hermetic: func() bool {
			settings, err := repositories.Settings.GetAll()
			return err != nil || settings.Agent.Hermetic
		},
		AutofetchMinutes: adeAutofetchMinutes(repositories),
		HomeDir:          userHome,
		RebaseTimeout:    rebaseTimeout,
		CallWait:         callWait,
		TaskRequestWait:  taskRequestWait,
		Now:              time.Now,
	})
	tracker.SetStoppedHandler(board.OnTUIStopped)
	tracker.SetAgentStartedHandler(board.OnTUIAgentStarted)
	tracker.SetStartedHandler(board.OnTUIStarted)
	tracker.SetTurnEndHandler(board.OnTurnEnd)
	tracker.SetAnswerHandlers(board.OnStop, board.OnCompact)
	board.ReattachRuns(context.Background())
	board.RestoreRunnerGrants(tracker.Reattached(), runs.AdoptedIDs())
	if err := board.Recover(tracker.Reattached()...); err != nil {
		slog.Warn("ade: recover task board", "scope", "ade", "err", err)
	}
	board.Start()
	return board
}

// adeGitPathSetting reads git.gitPath verbatim; only Discovery.Status resolves it, so the board
// uses GitStatus().Path.
func adeGitPathSetting(repositories *repos.Repos) func() string {
	return func() string {
		settings, err := repositories.Settings.GetAll()
		if err != nil {
			return ""
		}
		return settings.Git.GitPath
	}
}

// adeAutofetchMinutes echoes git.fetchAutoIntervalMinutes into the board.
func adeAutofetchMinutes(repositories *repos.Repos) func() int {
	return func() int {
		settings, err := repositories.Settings.GetAll()
		if err != nil {
			return 0
		}
		return settings.Git.FetchAutoIntervalMinutes
	}
}

// adeCloseTerminal is the board's CloseTerminal seam; terminal.Registry.Close never errors.
func adeCloseTerminal(registry *terminal.Registry) func(id string) error {
	return func(id string) error {
		registry.Close(id)
		return nil
	}
}

// shutdownTracker stops the hooks listener, drains its worker, then flushes lastActive so drained
// events count.
func shutdownTracker(tracker *ade.Tracker, hooks *harness.Hooks) {
	if err := hooks.Stop(); err != nil {
		slog.Warn("agent hooks: stop", "scope", "ade", "err", err)
	}
	if err := tracker.Close(); err != nil {
		slog.Warn("ade: close", "scope", "ade", "err", err)
	}
}

// newOpLog opens the persisted op log: interrupted rows become errors, old rows are pruned; storage
// failure leaves a memory-only log.
func newOpLog(repositories *repos.Repos) *oplog.Log {
	store := repositories.OpLog
	if err := store.ReconcileInterrupted("Kira Space quit while this ran."); err != nil {
		slog.Warn("op log: reconcile", "scope", "startup", "err", err)
	}
	if err := store.Prune(time.Now().Add(-oplog.Retention), oplog.MaxRows); err != nil {
		slog.Warn("op log: prune", "scope", "startup", "err", err)
	}
	l := oplog.New(oplog.WithStore(store))
	recent, err := store.Recent(oplog.FgCapacity)
	if err != nil {
		slog.Warn("op log: load", "scope", "startup", "err", err)
	}
	l.Seed(recent)
	return l
}

func wireGit(repositories *repos.Repos, userEnv *loginshell.UserEnv, locator cliprobe.Locator, hosts *githost.Registry, crSync gitsession.CRSyncConfig, repoFiles *repocfg.Store) gitWired {
	opLog := newOpLog(repositories)
	gitRunner := oplog.NewRecordingRunner(gitclient.NewUserExecRunner(userEnv), opLog)
	gitDiscovery := gitclient.NewDiscovery(locator, gitRunner, cliprobe.NewRealClock())
	gitRegistry := gitsession.NewRegistry(gitRunner)
	if hosts != nil {
		gitRegistry.Hosts = githost.Selector{Registry: hosts}
	}
	gitRegistry.OpLog = opLog
	gitRegistry.Settings = func() (protectedBranches []string, autoFetchMinutes int, gitPath string) {
		s, err := repositories.Settings.GetAll()
		if err != nil {
			slog.Warn("read git settings", "scope", "git", "err", err)
			return nil, 0, ""
		}
		return s.Git.ProtectedBranches, s.Git.FetchAutoIntervalMinutes, s.Git.GitPath
	}
	gitRegistry.RepoSettingsGet = repoFiles.Settings
	gitRegistry.RepoSettingsSet = repoFiles.Patch
	gitRegistry.CRStore = repositories.GitHostChangeRequests
	gitRegistry.CRSync = crSync

	askpassBroker, err := gitaskpass.New(gitaskpass.Options{})
	if err != nil {
		slog.Warn("start askpass broker", "scope", "startup", "err", err)
		askpassBroker = nil
	}

	gitRouter := gitrpc.New(gitrpc.Deps{
		Discovery: gitDiscovery, Runner: gitRunner, Registry: gitRegistry, ServerVersion: buildinfo.Version,
		Askpass: askpassBroker,
		DateFormat: func() string {
			s, err := repositories.Settings.GetAll()
			if err != nil {
				slog.Warn("read date format", "scope", "git", "err", err)
				return "relative"
			}
			return s.Appearance.DateFormat
		},
	})
	return gitWired{
		runner: gitRunner, discovery: gitDiscovery, registry: gitRegistry,
		askpassBroker: askpassBroker, router: gitRouter, opLog: opLog,
	}
}

// wireTermBroker arbitrates phone-attached agent terminals; a phone reaches only a running TUI task
// session.
func wireTermBroker(tracker *ade.Tracker, registry *terminal.Registry, emitter appevent.Emitter) *mobileterm.Broker {
	return mobileterm.New(mobileterm.Deps{
		Registry: registry,
		Sessions: func(sessionID string) (string, bool) {
			tid, ok := tracker.TerminalOf(sessionID)
			if !ok {
				return "", false
			}
			rec, err := tracker.Get(sessionID)
			if err != nil || rec == nil || rec.Mode != model.AdeSessionModeTUI || rec.State != model.AdeSessionStateRunning || rec.TaskID == "" {
				return "", false
			}
			return tid, true
		},
		OnChange: func(h []mobileterm.Hold) { emitter.Emit(bridge.ChannelMobileTerminals, h) },
	})
}

// usageEnabled reads agent.usageEnabled fresh; a read failure counts as on.
func usageEnabled(repositories *repos.Repos) func() bool {
	return func() bool {
		s, err := repositories.Settings.GetAll()
		if err != nil {
			return true
		}
		return s.Agent.UsageEnabled
	}
}

// notifyPrefs reads agent.notify*; a read failure turns notifications off.
func notifyPrefs(repositories *repos.Repos) func() agentnotify.Prefs {
	return func() agentnotify.Prefs {
		s, err := repositories.Settings.GetAll()
		if err != nil {
			slog.Warn("notify: read settings", "scope", "notify", "err", err)
			return agentnotify.Prefs{}
		}
		c := s.Agent
		return agentnotify.Prefs{
			Enabled: c.NotifyEnabled, OnFinished: c.NotifyOnFinished, OnNeedsInput: c.NotifyOnNeedsInput,
			OnRunEnded: c.NotifyOnRunEnded, IncludeMessage: c.NotifyIncludeMessage,
		}
	}
}

// describeAgent names the ADE task, else the repository holding cwd, else cwd's basename.
func (w *Wired) describeAgent(terminalID, cwd string) agentnotify.Target {
	t := agentnotify.Target{}
	t.WindowKey, _ = w.TermRegistry.WindowOf(terminalID)
	if recordID, ok := w.Tracker.RecordOf(terminalID); ok {
		t.RecordID = recordID
		if rec, err := w.Tracker.Get(recordID); err == nil && rec != nil {
			t.TaskID = rec.TaskID
			if p, err := w.Agents.For(rec.Provider); err == nil {
				t.Agent = p.Label()
			}
			if title := w.taskTitle(rec.TaskID); title != "" {
				t.Name = title
			}
		}
	}
	if t.Name == "" {
		t.Name = w.repoNameFor(cwd)
	}
	return t
}

func (w *Wired) taskTitle(taskID string) string {
	task, err := w.Repos.AdeTasks.GetTask(taskID)
	if err != nil {
		return ""
	}
	return task.Title
}

func (w *Wired) repoNameFor(cwd string) string {
	if cwd == "" {
		return "Claude session"
	}
	repoList, err := w.Repos.CodeRepos.List()
	best, name := -1, ""
	if err == nil {
		for _, r := range repoList {
			if r.Root != "" && (cwd == r.Root || strings.HasPrefix(cwd, strings.TrimRight(r.Root, "/")+"/")) && len(r.Root) > best {
				best, name = len(r.Root), r.Name
			}
		}
	}
	if name == "" {
		return filepath.Base(cwd)
	}
	return name
}

// revealNote answers a notification click: focus the owning window and say what to show.
func (w *Wired) revealNote(n agentnotify.Note) {
	focus := w.AdeTask.FocusWindow
	if focus == nil {
		focus = w.Windows.Focus
	}
	if n.RecordID != "" {
		if ok, err := w.AdeTask.FocusSession(context.Background(), adewire.FocusSessionArgs{SessionID: n.RecordID}); err == nil && ok {
			return
		}
	}
	if n.TerminalID != "" {
		if key, ok := w.TermRegistry.WindowOf(n.TerminalID); ok && focus(key) {
			w.Emitter.EmitTo(key, bridge.ChannelAgentRevealTerminal, map[string]string{"terminalId": n.TerminalID})
			return
		}
	}
	if key, ok := w.Windows.MainKey(); ok {
		focus(key)
		if n.ScriptRunID != "" {
			w.Emitter.EmitTo(key, bridge.ChannelAgentRevealScriptRun, map[string]string{"runId": n.ScriptRunID, "label": n.Title})
			return
		}
		if n.TaskID != "" {
			w.Emitter.EmitTo(key, bridge.ChannelAgentRevealTask, map[string]string{"taskId": n.TaskID})
		}
	}
}

// wireRepoConfig builds the repo config store, migrates legacy rows once and loads the folder.
func wireRepoConfig(repositories *repos.Repos, hosts *githost.Registry) *repocfg.Store {
	var ids []string
	if hosts != nil {
		for _, info := range hosts.Infos() {
			ids = append(ids, info.ID)
		}
	}
	store, err := repocfg.New(repocfg.Options{DB: repositories.CustomScripts.DB, Dir: configfs.ModuleDir(config.KiraSpaceHome(), repocfg.Folder), GitHosts: ids})
	if err != nil {
		panic(fmt.Sprintf("appwire: repo config (static schema): %v", err))
	}
	repositories.AdeRepoConfig.Files = store
	if err := store.Start(); err != nil {
		slog.Warn("repo config: start", "scope", "startup", "err", err)
	}
	return store
}

// watchRepoConfig routes repo file changes to git clients, board and renderer.
func (w *Wired) watchRepoConfig(events *bridge.Events) {
	w.RepoConfig.OnChange = func(changes []repocfg.Change) {
		for _, c := range changes {
			if !c.FromPatch && !reflect.DeepEqual(c.Old.Settings, c.New.Settings) {
				w.Git.router.EmitRepoSettingsChanged(c.Path, c.New.Settings)
			}
		}
		w.AdeBoard.RepoConfigChanged(changes)
	}
	w.RepoConfig.OnReload = func() { bridge.RepoConfigChanged(events) }
	w.RepoConfig.Watch()
}

func repoFile(store *repocfg.Store) func(repoID string) (string, *adewire.RepoProblem) {
	return func(repoID string) (string, *adewire.RepoProblem) {
		file, p := store.FileInfo(repoID)
		if file == "" {
			return "", nil
		}
		var problem *adewire.RepoProblem
		if p != nil {
			problem = &adewire.RepoProblem{Line: p.Line, Message: p.Message}
		}
		return strings.TrimSuffix(file, ".yaml"), problem
	}
}

func promptsPath(home string) string {
	return filepath.Join(configfs.ModuleDir(home, llmprompts.Folder), llmprompts.File)
}

// adeRunsDir holds the per-run MCP files; runtime state, not config.
func adeRunsDir(home string) string { return filepath.Join(home, "ade/runs") }
