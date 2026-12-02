package ade

import (
	"context"
	"encoding/json"
	"fmt"
	"log/slog"
	"path/filepath"
	"slices"
	"sort"
	"strings"
	"sync"
	"time"

	lru "github.com/hashicorp/golang-lru/v2"
	"golang.org/x/sync/errgroup"
	"golang.org/x/sync/singleflight"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adeflow"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/codeworkspace"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitaskpass"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitcred"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/githost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitprepare"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/agentcfg"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/agentsandbox"
	"github.com/kirathecat/kira-studio/internal/approvals"
	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/llmprompts"
	"github.com/kirathecat/kira-studio/internal/prompts"
	"github.com/kirathecat/kira-studio/internal/scriptruns"
	"github.com/kirathecat/kira-studio/internal/scripts"
	"github.com/kirathecat/kira-studio/packages/theme/src/i18n"
)

// board.go is the ADE engine: tasks hold branches across repos; this type assembles the
// adewire.Board snapshot from the task store plus git facts. It returns wire types directly
// (internal/bridge/adewire is a pure type leaf the layering test allows). Shared git fact helpers
// live in gitfacts.go.

const (
	boardConnID    = gitsession.ConnID("ade-board")
	boardConnLabel = "Kira Space ade board"
	boardFanOut    = 4
)

// TaskBoardDeps is NewTaskBoard's construction seam.
type TaskBoardDeps struct {
	Tasks *repos.AdeTaskRepo
	// PromptSink receives the "move to next stage" prompt a finished handover raises; nil drops it.
	PromptSink prompts.Sink
	// Approvals holds the branch requests agents raise; nil drops them (the call then times out).
	Approvals  *approvals.Queue
	Statuses   *repos.AdeStatusRepo
	RepoConfig *repos.AdeRepoConfigRepo
	Facts      *repos.AdeFactsRepo
	CodeRepos  *repos.CodeReposRepo
	// GitRepoSettings reads a repo's effective settings from its repo file.
	GitRepoSettings func(repoID string) (model.GitRepoSettings, error)
	Registry        *gitsession.Registry
	// GitStatus is the app's git discovery (cached); every rebase-conflict check consults it first.
	GitStatus func(ctx context.Context) gitclient.GitStatus
	Askpass   *gitaskpass.Broker
	Workflows *adeflow.Reader
	// NamesMarker, BackupDir and KeepStem drive the one-time readable names migration at Start. An empty
	// NamesMarker disables it. BackupDir is the backup folder prefix (a UTC stamp is appended). KeepStem
	// reports a file that came from the shared repo, which keeps its stem; nil keeps none.
	NamesMarker string
	BackupDir   string
	KeepStem    func(module, file string) bool
	// Proofs attaches validation-proof sessions to tasks; nil turns the proof tools off.
	Proofs ProofLinks
	// DbMcp mints the per-session Kira Studio server entry; nil makes a db_mcp step fail to launch.
	DbMcp DbMcpSessions
	// DbAudit reads the Kira Studio audit trail of a task.
	DbAudit DbAuditReader
	// Runner spawns git for repo identification (folder import).
	Runner gitclient.Runner
	// Ops is the operation log: agent sessions, worktree setups and MCP tool calls land in it.
	Ops *oplog.Log
	// Scripts runs the environment deploy-sha scripts; nil = the OS runner.
	Scripts gitprepare.Runner
	// Logs stores run and worktree-setup logs; OnLog pushes each stored batch.
	Logs  *repos.AdeLogsRepo
	OnLog func(adewire.LogEvent)
	// Sessions stores the headless session rows; OnSessions fires when they change.
	Sessions   *repos.AdeSessionsRepo
	OnSessions func()
	// OnRateLimits receives the rate-limit windows a headless run's stream reports (nil = ignored).
	OnRateLimits func(harness.RateLimits)
	// OnRuns pushes changed runs on kira:adetask:runs.
	OnRuns func(adewire.RunsChangedEvent)
	// OnReview pushes a review step's change on kira:adetask:review.
	OnReview func(adewire.ReviewEvent)
	// AgentDir holds each run's MCP config file (0700 dir, 0600 files).
	AgentDir string
	// TasksDir holds each task's folder for runs and sessions on a task with no branch.
	TasksDir string
	// FilesDir is the root of the task file folders, <home>/tasks (P643). Empty grants no folder.
	FilesDir string
	// TaskFiles is the index of the task folders' files; with FilesDir it turns the file layer on.
	TaskFiles *repos.TaskFilesRepo
	// Prompts resolves the editable LLM prompt texts; nil means the registry defaults.
	Prompts llmprompts.Source
	// Agent resolves the provider of a new run. AgentBin overrides its CLI (a test points it at a fake).
	Agent    harness.Selector
	AgentBin string
	// ContextFile returns the path of the agent context for a run, "" for none; nil = none.
	ContextFile func() (string, error)
	// AgentConfig prepares the app's agent settings for a launch; nil = none.
	AgentConfig agentcfg.PrepareFunc
	// Tracker records and launches interactive (TUI) task sessions.
	Tracker *Tracker
	// CloseTerminal closes a running terminal by id (Archive).
	CloseTerminal func(terminalID string) error
	// Windows and ReviewWindows back review and Files windows; CloseWindow closes a native window
	// by key (Archive).
	Windows       *repos.WindowsRepo
	ReviewWindows *repos.AdeReviewWindowsRepo
	CloseWindow   func(key string) bool
	// CustomScripts and ScriptsHome resolve the smart script of a workflow step and its own folder.
	CustomScripts *scripts.Repo
	ScriptsHome   string
	// ScriptRuns reads which Run scripts are running, for the required services status; nil reads none.
	ScriptRuns *scriptruns.Repo
	// RepoServices returns a repo file's required services; nil = none.
	RepoServices func(repoID string) []model.ScriptRef
	// HeadlessSettingSources returns the ade.headlessSettingSources setting, read fresh per run.
	HeadlessSettingSources func() string
	// Servers is where a smart step's ticked MCP servers come from; the zero value reads the CLI.
	Servers agentcfg.ServerSource
	// Hermetic returns the agent.hermetic setting, read fresh per launch; nil = on.
	Hermetic func() bool
	// Sandbox confines headless agents (P287); nil = no sandbox. RunSandbox stores each run's
	// policy and denials.
	Sandbox    agentsandbox.Enforcer
	RunSandbox *repos.AdeRunSandboxRepo
	// SessionSandbox stores each manual step session's policy and denials (P511).
	SessionSandbox *repos.AdeSessionSandboxRepo
	// ArtifactSources append to the built-in task artifact sources.
	ArtifactSources []ArtifactSource
	// CallWait is how long a state call that waits (a branch, a rename, a lease) blocks before it
	// answers pending or waiting; 0 = defaultCallWait. Nothing is cancelled when it ends.
	CallWait time.Duration
	// TaskRequestWait is how long an orchestrator's create_task waits for the user; 0 = prompts.AnswerWait.
	TaskRequestWait time.Duration
	// RebaseTimeout bounds a rebase run; 0 = defaultRebaseTimeout.
	RebaseTimeout time.Duration
	// RepoFile names the repo file that applies to a repo (its stem, "" for none) and its error, if any.
	RepoFile func(repoID string) (stem string, problem *adewire.RepoProblem)
	// OnBoard pushes the coalesced change on kira:adetask:board.
	OnBoard func(adewire.BoardChangedEvent)
	// OnUpdates pushes a change of the tracked item updates on kira:adetask:updates.
	OnUpdates func()
	// TrackedItems stores the tracked item snapshots; nil turns the update watcher off.
	TrackedItems *repos.AdeTrackedItemsRepo
	// Updates tunes the update watcher.
	Updates     UpdatesConfig
	OnWorkflows func()
	OnRepos     func()
	// Credentials receives the remote ops' credential prompts, shown in Kira Space's windows.
	Credentials      *gitcred.Relay
	AutofetchMinutes func() int
	// HomeDir is the user home; worktrees go under WorktreesBase(HomeDir).
	HomeDir string
	Now     func() time.Time
	// LeaseQueues stores the lease queue names; nil keeps them in memory only.
	LeaseQueues LeaseQueueStore
	// OnLeases pushes a change of the lease queues, holders or waiters on kira:ade:leases.
	OnLeases func()
	// AdeSettings reads the ade settings the task list order depends on (workday hours, off days);
	// nil means the defaults.
	AdeSettings func() model.AdeSettings
	// LeaseTTL is how long a holder may stay silent; 0 = leases.DefaultTTL.
	LeaseTTL time.Duration
	// LeaseNow replaces Now for lease heartbeats (a flow-test seam); nil = Now.
	LeaseNow func() time.Time
	// LeaseElapsed counts only time the app ran (OQ-ADE-3); nil derives it from LeaseNow or Now.
	LeaseElapsed func() time.Duration
}

// TaskBoard is the v2 engine: one gitsession.Conn holding every repo a live task touches, a per-repo
// mutex serializing writes and remote ops, and per-repo fact caches.
type TaskBoard struct {
	deps TaskBoardDeps
	// sessionOps holds the op of each live headless agent session until its outcome lands.
	sessionOps sessionOps
	conn       *gitsession.Conn
	checker    *rebaseChecker
	ctx        context.Context
	cancel     context.CancelFunc

	// taskFiles holds the file session of each task branch's worktree, keyed by branch row id.
	taskFiles *codeworkspace.Registry
	// filesWin registers the open task Files windows (fileswindow.go).
	filesWin filesWindows

	importMu sync.Mutex // serializes repo imports (folder add, folder watch rescans)
	// afterImport runs after each repo a folder scan imports; tests flip state mid-scan with it.
	afterImport func(codeRepoID string)
	folderWMu   sync.Mutex
	folderW     map[string]*folderWatcher
	// watches holds the task folder watchers of tasks with a live agent grant (taskwatch.go).
	watchMu    sync.Mutex
	watches    map[string]*taskWatch
	grants     map[string]int // live Space grants per task, watched or not
	idle       *idleWatch     // board-wide watcher of task folders no agent watches (idlewatch.go)
	watchWG    sync.WaitGroup // final passes of stopped watchers
	stopFlowW  func()
	stopStepsW func()
	wfTimer    *time.Timer
	startOnce  sync.Once

	mu      sync.Mutex
	repoMus map[string]*sync.Mutex
	// tailRunning counts the Refresh tails running per repo; the board shows such a repo as updating.
	tailRunning map[string]int
	// remoteSlots queues ADE remote ops per repo (remoteop.go).
	remoteSlots map[string]chan struct{}
	// sandboxTargets maps a live sandboxed run id to its sandboxTarget.
	sandboxTargets sync.Map
	byGitRepoID    map[string]string // gitclient RepoID -> codeRepoID, populated on open
	gitRepoIDOf    map[string]string // codeRepoID -> gitclient RepoID
	caches         map[string]*repoCaches
	rebase         map[string]*rebaseCache
	boardTimer     *time.Timer
	recon          reconSched   // debounced reconcile per repo
	nextWT         sync.Map     // worktree parent dir -> the fresh folder offered to agents
	boardSched     boardChanges // changes the debounced scheduleBoard timer will announce
	bcache         boardCache
	artHost        artifactHost // last host kind per repo and running Artifacts confirm jobs (artifacthost.go)
	repoCfg        repoConfigCache
	facts          boardFacts
	wfMemo         *lru.Cache[string, wfMemoEntry]
	ops            singleflight.Group // identical in-flight user operations join (opdedupe.go)
	refreshTails   sync.WaitGroup     // background tails of Refresh calls
	history        historyMemo
	updates        *updateWatcher

	files *detailsFiles // nil without FilesDir and TaskFiles: Details stay in SQLite only

	panelEdits panelEdits // pending task panel edits per task (panelforward.go)

	restore restoreOffer // agents a restart cut, offered once per boot (restore.go)

	runMu            sync.Mutex                 // guards live, setupLive, archiving, taskMus, finishes, stepMsgs
	live             map[string]*liveRun        // run id -> its process
	tuiGrants        map[string]tuiBinding      // TUI record id -> the agent MCP grant its launch registered
	tuiSandbox       map[string]*liveTUISandbox // TUI record id -> its live sandbox
	setupLive        map[string]*liveRun        // branch id -> its running prepare script
	archiving        map[string]int             // task id -> archives in progress; blocks launches
	taskMus          map[string]*sync.Mutex     // task id -> serializes that task's run transitions
	envScriptMus     sync.Map                   // code repo id -> *sync.Mutex: one env-script pass per repo at a time
	finishes         map[string]agentmcp.Finish // run id -> last finish_step call
	claims           map[string]string          // branch id -> the smart script working in its worktree
	recoveredRebases []model.AdeRun             // rebase runs Recover interrupted; Start re-reads git for them
	stepMsgs         map[string]string          // task|step -> the Run dialog's edited message
	agent            *agentmcp.Server
	lease            *leaseState    // resource leases (leases.go)
	branchReqs       branchRequests // open agent branch requests (P408)
	taskReqs         taskRequests   // open orchestrator create_task requests (P571)
	stateFiles       stateFiles     // state.yaml writers and late answers (P643)
	runNotes         runNotes       // run notes held while an MCP call waits on the user
	wg               sync.WaitGroup // background setups and runs; Close waits
	closeMu          sync.Mutex     // orders goTracked's wg.Add before Close's wg.Wait
	closed           bool
}

// prompts is the source of every LLM prompt the board sends.
func (b *TaskBoard) prompts() llmprompts.Source {
	if b.deps.Prompts == nil {
		return llmprompts.Defaults()
	}
	return b.deps.Prompts
}

// NewTaskBoard builds the engine; Close releases it.
func NewTaskBoard(deps TaskBoardDeps) *TaskBoard {
	if deps.Now == nil {
		deps.Now = time.Now
	}
	ctx, cancel := context.WithCancel(oplog.WithOrigin(context.Background(), oplog.Origin{Module: oplog.ModuleADE, Trigger: oplog.TriggerAuto}))
	b := &TaskBoard{
		deps: deps, ctx: ctx, cancel: cancel, taskFiles: codeworkspace.NewRegistry(), wfMemo: newWorkflowMemo(), folderW: map[string]*folderWatcher{},
		repoMus: map[string]*sync.Mutex{}, remoteSlots: map[string]chan struct{}{}, tailRunning: map[string]int{}, facts: boardFacts{last: map[string]*repoLast{}, flight: map[string]*repoFlight{}}, byGitRepoID: map[string]string{}, gitRepoIDOf: map[string]string{},
		caches: map[string]*repoCaches{}, rebase: map[string]*rebaseCache{}, live: map[string]*liveRun{}, tuiGrants: map[string]tuiBinding{}, tuiSandbox: map[string]*liveTUISandbox{}, setupLive: map[string]*liveRun{},
		taskMus: map[string]*sync.Mutex{}, archiving: map[string]int{}, finishes: map[string]agentmcp.Finish{}, claims: map[string]string{}, stepMsgs: map[string]string{},
	}
	if deps.Approvals != nil {
		deps.Approvals.Register(approvals.KindBranchRequest, branchOwner{b})
		deps.Approvals.Register(approvals.KindTaskCreate, taskCreateOwner{b})
		deps.Approvals.Register(approvals.KindDetailsEdit, detailsOwner{b})
	}
	b.agent = agentmcp.NewServer(agentmcp.Options{Dir: deps.AgentDir, OnFinish: b.recordFinish, Space: b, Review: b, SandboxGit: b, Git: b, Orchestrator: b, Prompts: b.prompts(), OnToolCall: b.mcpRecorder})
	if deps.Tracker != nil {
		deps.Tracker.deps.Ops, deps.Tracker.deps.OpSubject = deps.Ops, b.opSubject
	}
	b.conn = gitsession.NewConn(boardConnID, "ade-board", boardConnLabel, b.handleEmit)
	b.conn.Module = oplog.ModuleADE
	b.conn.RouteCredentials(func(ctx context.Context, req gitaskpass.Request) (string, bool) {
		return deps.Credentials.Ask(ctx, boardConnLabel, req)
	})
	b.checker = newRebaseChecker(ctx, deps.GitStatus, b.checkDone)
	b.updates = newUpdateWatcher(b, deps.Updates)
	b.initLeases()
	b.initDetails()
	return b
}

// track registers one background task with wg; false once Close ran. The caller owes a wg.Done.
func (b *TaskBoard) track() bool {
	b.closeMu.Lock()
	defer b.closeMu.Unlock()
	if b.closed {
		return false
	}
	b.wg.Add(1)
	return true
}

// runTracked runs fn on the caller's goroutine unless Close ran; Close waits for it.
func (b *TaskBoard) runTracked(fn func()) {
	if !b.track() {
		return
	}
	defer b.wg.Done()
	fn()
}

// goTracked runs fn in the background; Close waits for it.
func (b *TaskBoard) goTracked(fn func()) {
	if !b.track() {
		return
	}
	go func() {
		defer b.wg.Done()
		fn()
	}()
}

// Close stops pending work and releases the Conn.
func (b *TaskBoard) Close() {
	b.cancel()
	b.closeMu.Lock()
	b.closed = true
	b.closeMu.Unlock()
	b.abandonAllBranchRequests()
	b.abandonAllTaskRequests()
	// Stop the MCP server first: a late finish_step must not start work after wg.Wait returns.
	if err := b.agent.Close(); err != nil {
		slog.Warn("ade: close agent server", "scope", "ade", "err", err)
	}
	b.mu.Lock()
	if b.boardTimer != nil {
		b.boardTimer.Stop()
	}
	if b.wfTimer != nil {
		b.wfTimer.Stop()
	}
	b.mu.Unlock()
	b.recon.stop()
	b.stopBoardPush()
	b.stopWatchers()
	b.stopTaskWatches()
	b.updates.close()
	b.checker.close()
	b.wg.Wait()
	b.taskFiles.CloseAll()
	b.conn.Close()
}

func (b *TaskBoard) handleEmit(method string, payload any) {
	if method != "repo.changed" {
		return
	}
	if ev, ok := payload.(gitsession.Event); ok {
		b.repoMoved(ev.RepoID)
		b.scheduleBoard()
		b.mu.Lock()
		codeID := b.byGitRepoID[ev.RepoID]
		b.mu.Unlock()
		if codeID != "" {
			b.repoMoved(codeID)
			b.reconcileSoon(codeID)
		}
	}
}

// checkDone is the conflict checker's completion hook: the repo's pair and branch states moved.
// jobID.repoID is the code repo id or its pairRepoID.
func (b *TaskBoard) checkDone(repoID string) {
	b.repoMoved(strings.TrimPrefix(repoID, pairRepoID("")))
	b.scheduleBoard()
}

// scheduleBoard debounces a board invalidation (a burst of ref moves or check completions).
func (b *TaskBoard) scheduleBoard() { b.scheduleBoardWith(allChanged) }

// scheduleBoardWith is scheduleBoard for a change of known scope; merged scopes announce together.
// The snapshot is dropped at once so a Board inside the debounce window recomputes.
func (b *TaskBoard) scheduleBoardWith(ch adewire.BoardChangedEvent) {
	b.invalidateBoard()
	b.mu.Lock()
	defer b.mu.Unlock()
	b.boardSched.merge(ch)
	if b.boardTimer != nil {
		b.boardTimer.Stop()
	}
	b.boardTimer = time.AfterFunc(adeRepoChangedDebounce, func() {
		b.mu.Lock()
		ev := b.boardSched.event()
		b.boardSched = boardChanges{}
		b.mu.Unlock()
		b.runTracked(func() { b.notifyBoardWith(ev) })
	})
}

func (b *TaskBoard) repoMutex(codeRepoID string) *sync.Mutex {
	b.mu.Lock()
	defer b.mu.Unlock()
	m, ok := b.repoMus[codeRepoID]
	if !ok {
		m = &sync.Mutex{}
		b.repoMus[codeRepoID] = m
	}
	return m
}

func (b *TaskBoard) cachesFor(codeRepoID string) (*repoCaches, *rebaseCache) {
	b.mu.Lock()
	defer b.mu.Unlock()
	c, ok := b.caches[codeRepoID]
	if !ok {
		c = newRepoCaches()
		b.caches[codeRepoID] = c
		b.rebase[codeRepoID] = newRebaseCache()
	}
	return c, b.rebase[codeRepoID]
}

// openRepo resolves the code repo to its root and opens it on the board's Conn.
func (b *TaskBoard) openRepo(ctx context.Context, codeRepoID string) (*gitsession.RepoEntry, error) {
	b.mu.Lock()
	gitID, known := b.gitRepoIDOf[codeRepoID]
	b.mu.Unlock()
	if known {
		if entry, ok := b.conn.Entry(gitID); ok {
			// Follow git.gitPath: the entry bakes the path at open time.
			// tooOld still reads through the open entry; only the checks fail.
			switch status := b.deps.GitStatus(ctx); status.Kind {
			case "ok":
				entry.Repo.SetGitPath(status.Path)
			case "tooOld":
			default:
				return nil, fmt.Errorf("ade: git is unavailable: %s", status.Kind)
			}
			return entry, nil
		}
	}
	rec, err := b.deps.CodeRepos.Get(codeRepoID)
	if err != nil {
		return nil, err
	}
	if rec == nil {
		return nil, fmt.Errorf("ade: board: code repo %s not found", codeRepoID)
	}
	status := b.deps.GitStatus(ctx)
	if status.Kind != "ok" {
		return nil, fmt.Errorf("ade: git is unavailable: %s", status.Kind)
	}
	summary, err := b.conn.Open(ctx, b.deps.Registry, status.Path, rec.Root)
	if err != nil {
		return nil, err
	}
	b.mu.Lock()
	b.byGitRepoID[summary.RepoID] = codeRepoID
	b.gitRepoIDOf[codeRepoID] = summary.RepoID
	b.mu.Unlock()
	entry, ok := b.conn.Entry(summary.RepoID)
	if !ok {
		return nil, fmt.Errorf("ade: board: repo entry missing for %s after open", codeRepoID)
	}
	return entry, nil
}

// boardData is one consistent read of the task store.
type boardData struct {
	tasks     []model.AdeTask
	statuses  []model.AdeTaskStatus
	defaults  model.AdeStatusDefaults
	branches  []model.AdeTaskBranch
	plan      []model.AdeTaskPlanRow
	runs      map[string][]model.AdeRun
	reviews   map[string]model.AdeReview
	setups    map[string]model.AdeWorktreeSetup
	history   []adewire.HistoryEntry
	handovers map[string]repos.BoardHandover
}

func (b *TaskBoard) load() (boardData, error) {
	var d boardData
	var err error
	if d.tasks, err = b.deps.Tasks.ListLive(); err != nil {
		return d, err
	}
	if d.statuses, err = b.deps.Statuses.List(); err != nil {
		return d, err
	}
	if d.defaults, err = b.deps.Statuses.Defaults(); err != nil {
		return d, err
	}
	if d.branches, err = b.deps.Tasks.BranchesLive(); err != nil {
		return d, err
	}
	if d.plan, err = b.deps.Tasks.PlanRows(); err != nil {
		return d, err
	}
	if d.runs, err = b.deps.Tasks.RunsByLiveTask(); err != nil {
		return d, err
	}
	if d.reviews, err = b.deps.Tasks.Reviews(); err != nil {
		return d, err
	}
	if d.setups, err = b.deps.Tasks.SetupByBranch(); err != nil {
		return d, err
	}
	if d.history, err = b.historyEntries(); err != nil {
		return d, err
	}
	d.handovers, err = b.deps.Tasks.BoardHandovers()
	return d, err
}

// branchesByRepo groups branches by code repo, repos sorted by id for stable output.
func branchesByRepo(branches []model.AdeTaskBranch) (ids []string, by map[string][]model.AdeTaskBranch) {
	by = make(map[string][]model.AdeTaskBranch)
	for _, br := range branches {
		by[br.CodeRepoID] = append(by[br.CodeRepoID], br)
	}
	ids = make([]string, 0, len(by))
	for id := range by {
		ids = append(ids, id)
	}
	sort.Strings(ids)
	return ids, by
}

// buildBoard assembles the snapshot Board shares. It never blocks on a rebase-conflict check: a miss
// reports `checking` and queues the check.
func (b *TaskBoard) buildBoard(ctx context.Context) (adewire.Board, error) {
	d, err := b.load()
	if err != nil {
		return adewire.Board{}, err
	}
	if b.bcache.afterLoad != nil {
		b.bcache.afterLoad()
	}
	repoIDs, byRepo := branchesByRepo(d.branches)
	shared, err := b.loadBoardShared(d.branches)
	if err != nil {
		return adewire.Board{}, err
	}
	results := make(map[string]*repoResult, len(repoIDs))
	var mu sync.Mutex
	g, gctx := errgroup.WithContext(ctx)
	g.SetLimit(boardFanOut)
	for _, id := range repoIDs {
		g.Go(func() error {
			res := b.repoFactsDeadlined(gctx, id, byRepo[id], d.setups, shared)
			mu.Lock()
			results[id] = res
			mu.Unlock()
			return nil
		})
	}
	if err := g.Wait(); err != nil {
		return adewire.Board{}, err
	}

	writes := model.AdeBranchFactWrites{Recounted: map[string]bool{}, Merged: map[string]model.AdeBranchMerge{}, Unmerged: map[string]string{}}
	for _, id := range repoIDs {
		res := results[id]
		writes.HadCommits = append(writes.HadCommits, res.hadCommits...)
		for k, v := range res.recounted {
			writes.Recounted[k] = v
		}
		for k, v := range res.merged {
			writes.Merged[k] = v
		}
		for k, v := range res.unmerged {
			writes.Unmerged[k] = v
		}
		b.applyChecks(id, res)
	}
	board := b.assemble(d, repoIDs, results)
	var marks []model.AdeBranchMark
	for _, id := range repoIDs {
		marks = append(marks, results[id].marks...)
	}
	b.writeBoardMarks(writes, marks)
	return board, nil
}

// writeBoardMarks persists what a build computed, off the build's path. The board already shows
// the computed values; the writes only spare the next build. Every write is idempotent, so two
// builds writing the same mark is harmless. A written row makes the next build reread it, and a
// build that ran inside the write window read the old marks (stored target mark, HadCommits, a
// merge time of its own clock), so the landing pushes the board.
func (b *TaskBoard) writeBoardMarks(w model.AdeBranchFactWrites, marks []model.AdeBranchMark) {
	if len(w.HadCommits) == 0 && len(w.Recounted) == 0 && len(w.Merged) == 0 && len(w.Unmerged) == 0 && len(marks) == 0 {
		return
	}
	b.goTracked(func() {
		ok := true
		if err := b.deps.Tasks.MarkBranchFacts(w); err != nil {
			slog.Warn("ade board: mark branch facts", "scope", "ade", "err", err)
			ok = false
		}
		for _, m := range marks {
			if b.deps.Facts == nil {
				break
			}
			if err := b.deps.Facts.UpsertMark(m); err != nil {
				slog.Warn("ade board: save mark", "scope", "ade", "branch", m.BranchID, "err", err)
				ok = false
			}
		}
		if ok {
			b.notifyBoard()
		}
	})
}

// applyChecks fills each visible branch's conflict state from the checker, queueing a miss.
func (b *TaskBoard) applyChecks(repoID string, res *repoResult) {
	_, cache := b.cachesFor(repoID)
	for id, job := range res.jobs {
		br := res.branches[id]
		st, known := b.checker.peek(repoID, cache, job.key)
		if !known {
			b.checker.request(job)
			st = rebaseState{Check: conflictChecking, Paths: []string{}}
		}
		br.ConflictCheck, br.ConflictsIfRebased, br.ConflictCheckReason = st.Check, st.Paths, st.Reason
		res.branches[id] = br
	}
}

func (b *TaskBoard) assemble(d boardData, repoIDs []string, results map[string]*repoResult) adewire.Board {
	branchByTask := make(map[string][]string)
	branches := make([]adewire.Branch, 0, len(d.branches))
	for _, sb := range d.branches {
		wb, ok := results[sb.CodeRepoID].branches[sb.ID]
		if !ok {
			continue
		}
		branches = append(branches, wb)
		branchByTask[sb.TaskID] = append(branchByTask[sb.TaskID], sb.ID)
	}

	tasks := make([]adewire.Task, 0, len(d.tasks))
	liveWf := b.liveWorkflows()
	for _, t := range d.tasks {
		wt := b.toWireTask(t, branchByTask[t.ID], d.runs[t.ID], d.reviews)
		b.decorateTask(&wt, t, liveWf)
		applyHandovers(&wt, d.handovers[t.ID])
		tasks = append(tasks, wt)
	}
	b.badgeTasks(tasks)
	b.applyParents(tasks)

	plan := adewire.Plan{Day: map[string]string{}, Order: make([]string, 0, len(d.tasks)), QueuedAfter: map[string]string{}, Unpushed: map[string]bool{}, Backlog: []string{}}
	live := make(map[string]bool, len(d.tasks))
	for _, t := range d.tasks {
		live[t.ID] = true
	}
	for _, p := range d.plan {
		if !live[p.TaskID] {
			continue
		}
		plan.Order = append(plan.Order, p.TaskID)
		if p.Backlog {
			plan.Backlog = append(plan.Backlog, p.TaskID)
		}
		if p.Day != nil {
			plan.Day[p.TaskID] = *p.Day
		}
	}
	for _, sb := range d.branches {
		if sb.QueuedAfter != "" {
			plan.QueuedAfter[sb.ID] = sb.QueuedAfter
		}
		if wb, ok := results[sb.CodeRepoID].branches[sb.ID]; ok && wb.Upstream != "" && wb.UpstreamAhead > 0 && wb.UpstreamBehind > 0 {
			plan.Unpushed[sb.ID] = true
		}
	}

	pairs := make([]adewire.Pair, 0)
	states := make([]adewire.RepoState, 0, len(repoIDs))
	for _, id := range repoIDs {
		pairs = append(pairs, results[id].pairs...)
		st := results[id].state
		if b.tailRunningFor(id) {
			st.Updating = true // PR merge checks and conflict-check requests still run
		}
		states = append(states, st)
	}

	autofetch := 0
	if b.deps.AutofetchMinutes != nil {
		autofetch = b.deps.AutofetchMinutes()
	}
	return adewire.Board{
		Tasks: tasks, Statuses: toWireStatuses(d.statuses), StatusDefaults: toWireDefaults(d.defaults), Branches: branches, Plan: plan, Pairs: pairs, History: d.history,
		Repos: states, WorktreeBasePath: WorktreesBase(b.deps.HomeDir), AutofetchMinutes: autofetch,
	}
}

func (b *TaskBoard) toWireTask(t model.AdeTask, branchIDs []string, runs []model.AdeRun, reviews map[string]model.AdeReview) adewire.Task {
	out := adewire.Task{
		ID: t.ID, Kind: t.Kind, Title: t.Title, Owner: t.Owner, HostURL: t.HostURL, HostLink: b.hostLink(t.HostURL), WorkflowID: t.WorkflowID,
		EntryStepID: t.EntryStepID, Since: map[string]int{}, Est: t.Est, Color: t.Color, CreatedAt: t.CreatedAt,
		StatusID: t.StatusID, StatusBy: t.StatusBy, StatusStep: t.StatusStep, ParentID: t.ParentID,
		BranchIDs: make([]string, 0, len(branchIDs)), Runs: make([]adewire.Run, 0, len(runs)),
		HandoverDrafts: []adewire.Handover{}, BranchRequestID: b.branchRequestOf(t.ID),
	}
	out.BranchIDs = append(out.BranchIDs, branchIDs...)
	if t.JiraKey != "" || t.JiraURL != "" {
		out.Jira = &adewire.TaskJira{Key: t.JiraKey, URL: t.JiraURL, Face: b.jiraFace(t.JiraKey, t.JiraURL)}
	}
	if t.SinceJSON != "" {
		if err := json.Unmarshal([]byte(t.SinceJSON), &out.Since); err != nil || out.Since == nil {
			out.Since = map[string]int{}
			slog.Warn("ade board: unreadable pass of task", "scope", "ade", "task", t.ID, "err", err)
		}
	}
	out.Runs = wireTaskRuns(runs, branchIDs, reviews, out.Runs)
	return out
}

type stepOnBranch struct{ step, branch string }

// indexRuns builds in one pass what each run in wireTaskRuns would otherwise rescan every run for.
func indexRuns(runs []model.AdeRun) (map[stepOnBranch][]int, map[string]*model.AdeRun) {
	backs := map[stepOnBranch][]int{}
	rounds := map[string]*model.AdeRun{}
	for i, r := range runs {
		switch {
		case r.Purpose == "" && r.State == model.AdeRunBack:
			k := stepOnBranch{r.StepID, r.BranchID}
			backs[k] = append(backs[k], r.Attempt)
		case r.Purpose == model.AdeRunPurposeReview:
			spec, err := roundSpec(r)
			if err != nil {
				continue
			}
			if best := rounds[spec.ReviewRunID]; best == nil || r.Attempt > best.Attempt {
				rounds[spec.ReviewRunID] = &runs[i]
			}
		}
	}
	return backs, rounds
}

func wireTaskRuns(runs []model.AdeRun, branchIDs []string, reviews map[string]model.AdeReview, dst []adewire.Run) []adewire.Run {
	live := make(map[string]bool, len(branchIDs))
	for _, id := range branchIDs {
		live[id] = true
	}
	backs, rounds := indexRuns(runs)
	for _, r := range runs {
		if r.Purpose == model.AdeRunPurposeReview { // a round shows through its review run
			continue
		}
		if r.BranchID != "" && !live[r.BranchID] { // history of a detached branch
			continue
		}
		w := toWireRun(r)
		if r.Purpose == "" {
			for _, a := range backs[stepOnBranch{r.StepID, r.BranchID}] {
				if a <= r.Attempt {
					w.Returns++
				}
			}
		}
		if rev, ok := reviews[r.ID]; ok {
			w.Review = reviewWire(r, rev, rounds[r.ID])
		}
		dst = append(dst, w)
	}
	return dst
}

func toWireRun(r model.AdeRun) adewire.Run {
	run := adewire.Run{
		ID: r.ID, TaskID: r.TaskID, StepID: r.StepID, BranchID: r.BranchID, Attempt: r.Attempt,
		State: r.State, Loops: r.Loops, Note: r.Note, Summary: r.Summary, SessionID: r.SessionID,
		ExitCode: r.ExitCode, StartedAt: r.StartedAt, FinishedAt: r.FinishedAt, Outcome: r.Outcome, Purpose: r.Purpose,
		Resumable: runResumable(r),
	}
	return run
}

func toWireHistory(tasks []model.AdeTask, branches []model.AdeTaskBranch) []adewire.HistoryEntry {
	byTask := make(map[string][]model.AdeTaskBranch)
	for _, br := range branches {
		byTask[br.TaskID] = append(byTask[br.TaskID], br)
	}
	out := make([]adewire.HistoryEntry, 0, len(tasks))
	for _, t := range tasks {
		e := adewire.HistoryEntry{TaskID: t.ID, ParentID: t.ParentID, Title: taskTitle(t, byTask[t.ID]), JiraKey: t.JiraKey, CodeRepoIDs: []string{}, ArchivedAt: *t.ArchivedAt}
		seen := map[string]bool{}
		var latest int64
		allMerged := len(byTask[t.ID]) > 0
		for _, br := range byTask[t.ID] {
			if !seen[br.CodeRepoID] {
				seen[br.CodeRepoID] = true
				e.CodeRepoIDs = append(e.CodeRepoIDs, br.CodeRepoID)
			}
			if br.MergedAt == nil {
				allMerged = false
			} else if *br.MergedAt > latest {
				latest = *br.MergedAt
			}
		}
		if allMerged {
			e.MergedAt = &latest
		}
		out = append(out, e)
	}
	return out
}

// ChangeRequests resolves each created branch's change request and each used repo's host availability.
func (b *TaskBoard) ChangeRequests(ctx context.Context) (adewire.ChangeRequestsResult, error) {
	branches, err := b.deps.Tasks.BranchesLive()
	if err != nil {
		return adewire.ChangeRequestsResult{}, err
	}
	repoIDs, byRepo := branchesByRepo(branches)
	out := adewire.ChangeRequestsResult{Repos: make([]adewire.RepoHost, 0, len(repoIDs)), Branches: map[string]adewire.ChangeRequest{}, BranchURLs: map[string]string{}}
	var mu sync.Mutex
	rows := make(map[string]adewire.RepoHost, len(repoIDs))
	g, gctx := errgroup.WithContext(ctx)
	g.SetLimit(boardFanOut)
	for _, id := range repoIDs {
		g.Go(func() error {
			entry, err := b.openRepo(gctx, id)
			if err != nil {
				slog.Warn("ade board: prs open repo", "scope", "ade", "repo", id, "err", err)
				b.artHost.setKind(id, "unavailable")
				mu.Lock()
				rows[id] = adewire.RepoHost{CodeRepoID: id, Kind: "unavailable"}
				mu.Unlock()
				return nil
			}
			kind, host, found, urls := resolveRepoHost(gctx, entry, byRepo[id])
			if gctx.Err() == nil {
				b.artHost.setKind(id, kind)
			}
			mu.Lock()
			rows[id] = adewire.RepoHost{CodeRepoID: id, Kind: kind, Host: host}
			for k, v := range found {
				out.Branches[k] = v
			}
			for k, v := range urls {
				out.BranchURLs[k] = v
			}
			mu.Unlock()
			return nil
		})
	}
	_ = g.Wait() // per-repo failures are reported as kind "unavailable", never as an error
	for _, id := range repoIDs {
		out.Repos = append(out.Repos, rows[id])
	}
	return out, nil
}

// resolveRepoHost resolves the repo's host and each branch's change request and web page. kind is
// the first non-ok lookup kind, else "ok".
func resolveRepoHost(ctx context.Context, entry *gitsession.RepoEntry, branches []model.AdeTaskBranch) (kind string, host *githost.Info, found map[string]adewire.ChangeRequest, urls map[string]string) {
	kind = "ok"
	if info, ok := entry.HostInfo(ctx); ok {
		host = &info
	}
	found, urls = map[string]adewire.ChangeRequest{}, map[string]string{}
	type lookup struct {
		url string
		res gitsession.ChangeRequestLookup
	}
	rows := make([]lookup, len(branches))
	var g errgroup.Group
	g.SetLimit(boardFanOut)
	for i, br := range branches {
		if br.Name == "" {
			continue
		}
		g.Go(func() error {
			if u, ok := entry.BranchURL(ctx, br.Name); ok {
				rows[i].url = u
			}
			rows[i].res = entry.ResolveBranchChangeRequest(ctx, br.Name)
			return nil
		})
	}
	_ = g.Wait()
	// Merged in branch order, so the reported kind is the last failing branch's, as when serial.
	for i, br := range branches {
		if br.Name == "" {
			continue
		}
		if rows[i].url != "" {
			urls[br.ID] = rows[i].url
		}
		res := rows[i].res
		if res.Kind != "ok" {
			kind = res.Kind
		} else if len(res.ChangeRequests) > 0 {
			cr := res.ChangeRequests[0]
			found[br.ID] = wireChangeRequest(cr)
		}
	}
	return kind, host, found, urls
}

// wireChangeRequest is a live change request with the status the PR glyph shows.
func wireChangeRequest(cr githost.ChangeRequest) adewire.ChangeRequest {
	return adewire.ChangeRequest{
		Number: cr.Number, Title: cr.Title, State: cr.State, URL: cr.URL, BaseRef: cr.BaseRef, ChecksState: cr.ChecksState,
		ReviewDecision: cr.ReviewDecision, Mergeable: cr.Mergeable, AutoMerge: cr.AutoMerge,
	}
}

// Refresh fetches the given repos (none = every repo a live task uses; the UI sends the ids it shows)
// and returns once branch facts are computed; PR merge marks, conflict checks and the tracked-updates
// pass finish in the background and push the board.
func (b *TaskBoard) Refresh(ctx context.Context, codeRepoIDs []string) (adewire.RefreshResult, error) {
	if len(codeRepoIDs) == 0 {
		branches, err := b.deps.Tasks.BranchesLive()
		if err != nil {
			return adewire.RefreshResult{}, err
		}
		codeRepoIDs, _ = branchesByRepo(branches)
	}
	rows := make([]adewire.RepoRefresh, len(codeRepoIDs))
	tails := make([]refreshTailJob, len(codeRepoIDs))
	g, gctx := errgroup.WithContext(ctx)
	g.SetLimit(boardFanOut)
	for i, id := range codeRepoIDs {
		g.Go(func() error {
			var fn func(context.Context)
			rows[i], fn = b.refreshRepo(gctx, id)
			tails[i] = refreshTailJob{id: id, fn: fn}
			return nil
		})
	}
	_ = g.Wait() // refreshRepo reports failures per repo
	for _, id := range codeRepoIDs {
		b.repoMoved(id)
		b.reconcileSoon(id)
	}
	// Mark the repos before the push so the board it carries shows them updating.
	started := b.track()
	if started {
		b.markTails(tails, 1)
	}
	b.notifyBoard()
	// PR merge checks, queued conflict checks and the tracked-updates pass finish after the call
	// returns; the board push at the end carries them.
	if started {
		b.refreshTails.Add(1)
		go func() {
			defer b.wg.Done()
			defer b.refreshTails.Done()
			b.runRefreshTails(tails)
		}()
	}
	return adewire.RefreshResult{Repos: rows}, nil
}

// WaitRefreshTails blocks until the background tails of every Refresh so far have finished and
// pushed the board. Flow tests use it to read a settled board; the UI relies on the push.
func (b *TaskBoard) WaitRefreshTails() { b.refreshTails.Wait() }

// refreshTailJob is one repo's tail of a Refresh; fn is nil when the repo's refresh failed.
type refreshTailJob struct {
	id string
	fn func(context.Context)
}

// markTails adds delta to the running-tail count of every repo with a tail.
func (b *TaskBoard) markTails(tails []refreshTailJob, delta int) {
	b.mu.Lock()
	defer b.mu.Unlock()
	for _, t := range tails {
		if t.fn == nil {
			continue
		}
		if b.tailRunning[t.id] += delta; b.tailRunning[t.id] <= 0 {
			delete(b.tailRunning, t.id)
		}
	}
}

func (b *TaskBoard) tailRunningFor(codeRepoID string) bool {
	b.mu.Lock()
	defer b.mu.Unlock()
	return b.tailRunning[codeRepoID] > 0
}

func (b *TaskBoard) runRefreshTails(tails []refreshTailJob) {
	var tg errgroup.Group
	tg.SetLimit(boardFanOut)
	for _, tail := range tails {
		if tail.fn != nil {
			tg.Go(func() error { tail.fn(b.ctx); return nil })
		}
	}
	_ = tg.Wait()
	b.notifyBoard() // the repos stay updating until the tracked-updates pass ends
	b.updates.run(b.ctx, true)
	b.markTails(tails, -1)
	b.notifyBoard()
}

func refreshFailure(id string, err error) adewire.RepoRefresh {
	return adewire.RepoRefresh{CodeRepoID: id, MergedInto: []adewire.MergedInto{},
		Error: &adewire.RemoteOpError{Kind: "Unknown", Message: err.Error()}}
}

// refreshFetched is what refreshRepo's locked section hands the rest of the refresh.
type refreshFetched struct {
	entry       *gitsession.RepoEntry
	remote      string
	hasRemote   bool
	beforeTips  map[string]string
	marksBefore map[string]model.AdeBranchMark
}

// refreshRepo fetches one repo and returns its result. The repo mutex is held for the before-state
// and the fetch only; facts and marks follow outside it. tail is the rest of the refresh (PR merge
// checks, conflict-check requests): Refresh runs it in the background and pushes the board when done.
// tail is nil when the refresh failed.
func (b *TaskBoard) refreshRepo(ctx context.Context, id string) (out adewire.RepoRefresh, tail func(context.Context)) {
	// Scripts run beside the fetch, outside the repo mutex: they can be slow and need nothing the
	// fetch brings, so a slow deploy check must not hold the fetch back.
	scriptsDone := make(chan struct{})
	go func() {
		defer close(scriptsDone)
		if err := b.RunEnvScripts(ctx, id); err != nil {
			slog.Warn("ade env scripts", "scope", "ade", "repo", id, "err", err)
		}
	}()
	defer func() { <-scriptsDone }()

	out = adewire.RepoRefresh{CodeRepoID: id, MergedInto: []adewire.MergedInto{}}
	f, fail := b.refreshFetch(ctx, id, &out)
	if fail != nil {
		return *fail, nil
	}
	if f == nil { // the fetch itself reported an error
		return out, nil
	}

	live, err := b.deps.Tasks.BranchesLive()
	if err != nil {
		return refreshFailure(id, err), nil
	}
	var mine []model.AdeTaskBranch
	for _, br := range live {
		if br.CodeRepoID == id {
			mine = append(mine, br)
		}
	}
	if f.hasRemote {
		if out.RefsChanged, err = countBranchRefsChanged(ctx, f.entry, mine, f.beforeTips, f.remote); err != nil {
			return refreshFailure(id, err), nil
		}
	}

	facts := b.repoFacts(ctx, id, mine, nil)
	out.MergedInto = newlyMerged(mine, facts, f.marksBefore)
	if err := b.deps.Tasks.MarkBranchFacts(model.AdeBranchFactWrites{HadCommits: facts.hadCommits, Recounted: facts.recounted, Merged: facts.merged, Unmerged: facts.unmerged}); err != nil {
		return refreshFailure(id, err), nil
	}
	return out, func(tctx context.Context) { b.refreshTail(tctx, id, f.entry, mine, facts) }
}

// refreshFetch is refreshRepo's locked section. It returns nil, nil after the fetch reported an
// error into out, and nil, failure when a step failed.
func (b *TaskBoard) refreshFetch(ctx context.Context, id string, out *adewire.RepoRefresh) (*refreshFetched, *adewire.RepoRefresh) {
	fail := func(err error) (*refreshFetched, *adewire.RepoRefresh) {
		r := refreshFailure(id, err)
		return nil, &r
	}
	// Opened once, before the locks: a broken repo logs one failed open per Refresh.
	entry, err := b.openRepo(ctx, id)
	if err != nil {
		return fail(err)
	}
	// The remote slot comes before repoMutex: a fetch queued behind a sandbox push waits without
	// the repo lock.
	if _, ok := entry.DefaultRemote(ctx); ok {
		slotCtx, release, err := b.holdRemoteSlot(ctx, id)
		if err != nil {
			return fail(err)
		}
		defer release()
		ctx = slotCtx
	}
	mu := b.repoMutex(id)
	mu.Lock()
	defer mu.Unlock()
	remote, hasRemote := entry.DefaultRemote(ctx)
	before, err := entry.BranchInventory(ctx)
	if err != nil {
		return fail(err)
	}
	marksBefore, err := b.marksOfRepo(id)
	if err != nil {
		return fail(err)
	}
	beforeTips := make(map[string]string, len(before))
	for _, r := range before {
		beforeTips[r.Ref] = r.Tip
	}
	if hasRemote {
		res, err := b.runRemote(ctx, id, entry, gitsession.RemoteOpParams{Kind: "fetch", Remote: remote, Prune: true})
		if err != nil {
			return fail(err)
		}
		if !res.OK {
			out.Error = remoteOpError(res.Error)
			return nil, nil
		}
	}
	return &refreshFetched{entry: entry, remote: remote, hasRemote: hasRemote, beforeTips: beforeTips, marksBefore: marksBefore}, nil
}

// refreshTail marks PR-merged branches and queues the conflict checks of the branches left. It does
// not wait for the checks: each pushes the board when it lands.
func (b *TaskBoard) refreshTail(ctx context.Context, id string, entry *gitsession.RepoEntry, mine []model.AdeTaskBranch, facts *repoResult) {
	prMerged := b.checkPrMerges(ctx, entry, mine, facts)
	if len(prMerged) > 0 {
		if err := b.deps.Tasks.MarkBranchFacts(model.AdeBranchFactWrites{Merged: prMerged}); err != nil {
			slog.Warn("ade refresh: mark pr merged", "scope", "ade", "repo", id, "err", err)
			root := entry.Summary.Root
			b.deps.Ops.Record(ctx, oplog.Meta{Category: oplog.CategoryGit, Kind: opRefreshTail, RepoRoot: root, RepoName: filepath.Base(root)},
				oplog.StatusError, "PR merge marks not saved: "+err.Error())
		}
	}
	b.checker.forgetFailures(id)
	b.checker.forgetFailures(pairRepoID(id))
	for branchID, job := range facts.jobs {
		if _, gone := prMerged[branchID]; gone {
			continue
		}
		b.checker.request(job)
	}
}

func remoteOpError(e *gitsession.RemoteOpError) *adewire.RemoteOpError {
	if e == nil {
		return nil
	}
	return &adewire.RemoteOpError{Kind: e.Kind, Message: e.Message, RemoteMessage: e.RemoteMessage}
}

// checkPrMerges is the squash/rebase-merge signal: a mine branch with own commits and a merged PR
// whose head is the local tip or descends from it counts as merged though its tip never became an
// ancestor of main. A name match alone is not enough: a reused name (setup.go feat/new-task) finds
// an old PR. Returns branch id -> merge record at the local tip.
func (b *TaskBoard) checkPrMerges(ctx context.Context, entry *gitsession.RepoEntry, branches []model.AdeTaskBranch, facts *repoResult) map[string]model.AdeBranchMerge {
	merged := map[string]model.AdeBranchMerge{}
	now := b.deps.Now().UnixMilli()
	var mu sync.Mutex
	g, gctx := errgroup.WithContext(ctx)
	g.SetLimit(boardFanOut)
	for _, br := range branches {
		wb, ok := facts.branches[br.ID]
		if !ok || br.Name == "" || br.Kind != model.AdeBranchKindMine || wb.MergedIntoMain || wb.Tip == "" || (!br.HadCommits && wb.Ahead == 0) {
			continue
		}
		g.Go(func() error {
			r := entry.ResolveBranchChangeRequest(gctx, br.Name)
			if r.Kind != "ok" || len(r.ChangeRequests) == 0 {
				return nil
			}
			cr := r.ChangeRequests[0]
			if cr.State != "merged" || cr.HeadSha == "" {
				return nil
			}
			if cr.HeadSha != wb.Tip {
				desc, err := entry.IsAncestor(gctx, wb.Tip, cr.HeadSha)
				if err != nil {
					slog.Debug("ade refresh: pr head not local", "scope", "ade", "branch", br.Name, "err", err)
					return nil
				}
				if !desc {
					return nil
				}
			}
			mu.Lock()
			merged[br.ID] = model.AdeBranchMerge{At: now, Tip: wb.Tip}
			mu.Unlock()
			return nil
		})
	}
	_ = g.Wait() // ResolveBranchChangeRequest reports disabled/unavailable instead of erroring
	return merged
}

// countBranchRefsChanged counts created branches plus main whose resolved tip moved across the fetch.
func countBranchRefsChanged(ctx context.Context, entry *gitsession.RepoEntry, branches []model.AdeTaskBranch, beforeTips map[string]string, remote string) (int, error) {
	after, err := entry.BranchInventory(ctx)
	if err != nil {
		return 0, err
	}
	afterTips := make(map[string]string, len(after))
	for _, r := range after {
		afterTips[r.Ref] = r.Tip
	}
	mainRefName, _, hasMain, err := entry.MainRef(ctx)
	if err != nil {
		return 0, err
	}
	changed := 0
	for _, br := range branches {
		if br.Name == "" {
			continue
		}
		if row, found := resolveQueuedRef(after, br.Name, remote); found && beforeTips[row.Ref] != afterTips[row.Ref] {
			changed++
		}
	}
	if hasMain && beforeTips[mainRefName] != afterTips[mainRefName] {
		changed++
	}
	return changed, nil
}

// ForcePush pushes one created branch with lease. A refusal (protected branch, no remote tip)
// returns as the result's error.
func (b *TaskBoard) ForcePush(ctx context.Context, branchID string) (adewire.ForcePushResult, error) {
	return joinOp(ctx, b, opKey("forcePush", branchID), func(ctx context.Context) (adewire.ForcePushResult, error) { return b.forcePush(ctx, branchID) })
}

func (b *TaskBoard) forcePush(ctx context.Context, branchID string) (adewire.ForcePushResult, error) {
	br, err := b.deps.Tasks.GetBranch(branchID)
	if err != nil {
		return adewire.ForcePushResult{}, err
	}
	out := adewire.ForcePushResult{BranchID: branchID}
	if br.Name == "" {
		out.Error = &adewire.RemoteOpError{Kind: "Unknown", Message: i18n.T("backend.space.ade.branchNotCreated.body", nil)}
		return out, nil
	}
	// Slot before repoMutex: queued behind another remote op, the push waits without the repo lock.
	ctx, release, err := b.holdRemoteSlot(ctx, br.CodeRepoID)
	if err != nil {
		out.Error = &adewire.RemoteOpError{Kind: "Unknown", Message: err.Error()}
		return out, nil
	}
	defer release()
	mu := b.repoMutex(br.CodeRepoID)
	mu.Lock()
	defer mu.Unlock()
	entry, err := b.openRepo(ctx, br.CodeRepoID)
	if err != nil {
		return adewire.ForcePushResult{}, err
	}
	remote := forcePushRemote(ctx, entry, br.Name)
	pf, err := entry.PushPreflight(ctx, remote, br.Name)
	if err != nil {
		out.Error = &adewire.RemoteOpError{Kind: "Unknown", Message: err.Error()}
		return out, nil
	}
	res, err := b.runRemote(ctx, br.CodeRepoID, entry, gitsession.RemoteOpParams{
		Kind: "forcePush", Remote: remote, Branch: br.Name, ExpectedRemoteTip: pf.RemoteTip,
	})
	if err != nil {
		out.Error = &adewire.RemoteOpError{Kind: "Unknown", Message: err.Error()}
		return out, nil
	}
	out.Error = remoteOpError(res.Error)
	b.notifyBoard()
	return out, nil
}

// lastFetchAt reads the worktree's own FETCH_HEAD: git writes it per linked worktree, not in the common dir.
func lastFetchAt(entry *gitsession.RepoEntry) *int64 {
	info, err := fileservice.Host().Stat(filepath.Join(entry.Summary.GitDir, "FETCH_HEAD"))
	if err != nil {
		return nil
	}
	v := info.ModTime.UnixMilli()
	return &v
}

// applyParents names each child's orchestrator and whether it is archived, even when the parent is off the
// board.
func (b *TaskBoard) applyParents(tasks []adewire.Task) {
	var parents []string
	for _, t := range tasks {
		if t.ParentID != "" && !slices.Contains(parents, t.ParentID) {
			parents = append(parents, t.ParentID)
		}
	}
	if len(parents) == 0 {
		return
	}
	titles, err := b.deps.Tasks.TaskTitles(parents)
	if err != nil {
		slog.Warn("ade board: parent titles", "scope", "ade", "err", err)
		return
	}
	for i := range tasks {
		if p, ok := titles[tasks[i].ParentID]; ok {
			tasks[i].ParentTitle, tasks[i].ParentArchived = p.Title, p.Archived
		}
	}
}
