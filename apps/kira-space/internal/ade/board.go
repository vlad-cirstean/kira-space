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
	"sync/atomic"
	"time"

	"github.com/jellydator/ttlcache/v3"
	"golang.org/x/sync/errgroup"
	"golang.org/x/sync/singleflight"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adeflow"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/codeworkspace"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitaskpass"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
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
	"github.com/kirathecat/kira-studio/internal/secrets"
	"github.com/kirathecat/kira-studio/internal/tokenauth"
	"github.com/kirathecat/kira-studio/packages/theme/src/i18n"
)

const (
	boardConnID    = gitsession.ConnID("ade-board")
	boardConnLabel = "Kira Space ade board"
	boardFanOut    = 4
)

// TaskBoardDeps is NewTaskBoard's construction seam.
type TaskBoardDeps struct {
	Tasks *repos.AdeTaskRepo
	// PromptSink receives the handover's "move to next stage" prompt; nil drops it.
	PromptSink prompts.Sink
	// Approvals holds agent branch requests; nil drops them and the call times out.
	Approvals       *approvals.Queue
	Statuses        *repos.AdeStatusRepo
	RepoConfig      *repos.AdeRepoConfigRepo
	Facts           *repos.AdeFactsRepo
	CodeRepos       *repos.CodeReposRepo
	GitRepoSettings func(repoID string) (model.GitRepoSettings, error)
	Registry        *gitsession.Registry
	// GitStatus is the cached git discovery every conflict check consults first.
	GitStatus func(ctx context.Context) gitclient.GitStatus
	Askpass   *gitaskpass.Broker
	Workflows *adeflow.Reader
	// NamesMarker, BackupDir and KeepStem drive the one-time names migration at Start.
	NamesMarker string
	BackupDir   string
	KeepStem    func(module, file string) bool
	// Proofs attaches proof sessions to tasks; nil disables the proof tools.
	Proofs ProofLinks
	// DbMcp mints the per-session Kira Studio server entry; nil fails db_mcp launches.
	DbMcp DbMcpSessions
	// AgentRunner says where a launch's agent runs; nil keeps every grant on this process's own
	// listeners. GrantStore keeps the grants of runner agents across restarts.
	AgentRunner RunnerHost
	// Hosts runs the tasks of Docker hosts; nil keeps every task Local.
	Hosts      HostPlace
	GrantStore tokenauth.Store
	// Masks seals a prepare script's secret mask while it runs on the runner; nil keeps it local.
	Masks   *secrets.Store
	DbAudit DbAuditReader
	Runner  gitclient.Runner
	// Ops is the operation log for sessions, setups and MCP calls.
	Ops *oplog.Log
	// Scripts runs the deploy-sha scripts; nil means the OS runner.
	Scripts gitprepare.Runner
	// Logs stores run and worktree-setup logs; OnLog pushes each batch.
	Logs  *repos.AdeLogsRepo
	OnLog func(adewire.LogEvent)
	// Sessions stores headless session rows; OnSessions fires on change.
	Sessions   *repos.AdeSessionsRepo
	OnSessions func()
	// OnRateLimits receives headless-run rate-limit windows; nil ignores them.
	OnRateLimits func(harness.RateLimits)
	// OnRuns pushes changed runs on kira:adetask:runs.
	OnRuns func(adewire.RunsChangedEvent)
	// OnReview pushes a review step's change on kira:adetask:review.
	OnReview func(adewire.ReviewEvent)
	// AgentDir holds each run's MCP config file (0700 dir, 0600 files).
	AgentDir string
	// TasksDir holds folders for tasks with no branch.
	TasksDir string
	// FilesDir is the task folders' root, <home>/tasks; empty grants none.
	FilesDir string
	// TaskFiles indexes task folder files; with FilesDir it enables the file layer.
	TaskFiles *repos.TaskFilesRepo
	// Prompts resolves editable LLM prompt texts; nil means registry defaults.
	Prompts llmprompts.Source
	// Agent resolves a new run's provider; AgentBin overrides its CLI (tests use a fake).
	Agent    harness.Selector
	AgentBin string
	// ContextFile returns a run's agent context path, "" for none; nil means none.
	ContextFile func() (string, error)
	// AgentConfig prepares the app's agent settings for a launch; nil = none.
	AgentConfig   agentcfg.PrepareFunc
	Tracker       *Tracker
	CloseTerminal func(terminalID string) error
	// Windows and ReviewWindows back review and Files windows; CloseWindow closes one by key.
	Windows       *repos.WindowsRepo
	ReviewWindows *repos.AdeReviewWindowsRepo
	CloseWindow   func(key string) bool
	// CustomScripts and ScriptsHome resolve a step's smart script and its folder.
	CustomScripts *scripts.Repo
	ScriptsHome   string
	// Environment reads a referenced script's environment binding; nil gives it none.
	Environment scripts.EnvSource
	// ScriptRuns reports running Run scripts for the services status; nil reads none.
	ScriptRuns   *scriptruns.Repo
	RepoServices func(repoID string) []model.ScriptRef
	// HeadlessSettingSources returns its setting, read fresh per run.
	HeadlessSettingSources func() string
	// Servers supplies a smart step's ticked MCP servers; zero value reads the CLI.
	Servers agentcfg.ServerSource
	// Hermetic returns agent.hermetic, read fresh per launch; nil means on.
	Hermetic func() bool
	// Sandbox confines headless agents; nil means none. RunSandbox stores policy and denials.
	Sandbox         agentsandbox.Enforcer
	RunSandbox      *repos.AdeRunSandboxRepo
	SessionSandbox  *repos.AdeSessionSandboxRepo
	ArtifactSources []ArtifactSource
	// CallWait is how long a waiting call blocks before answering pending; 0 means default.
	CallWait time.Duration
	// TaskRequestWait is how long create_task waits for the user; 0 means prompts.AnswerWait.
	TaskRequestWait time.Duration
	// RebaseTimeout bounds a rebase run; 0 = defaultRebaseTimeout.
	RebaseTimeout time.Duration
	// RepoFile names a repo's repo file (its stem, "" for none) and its error.
	RepoFile func(repoID string) (stem string, problem *adewire.RepoProblem)
	// OnBoard pushes the coalesced change on kira:adetask:board.
	OnBoard func(adewire.BoardChangedEvent)
	// OnUpdates pushes a change of the tracked item updates on kira:adetask:updates.
	OnUpdates func()
	// TrackedItems stores the tracked item snapshots; nil turns the update watcher off.
	TrackedItems *repos.AdeTrackedItemsRepo
	Updates      UpdatesConfig
	OnWorkflows  func()
	OnRepos      func()
	// Credentials receives remote ops' credential prompts.
	Credentials      *gitcred.Relay
	AutofetchMinutes func() int
	// HomeDir is the user home; worktrees go under WorktreesBase(HomeDir).
	HomeDir string
	Now     func() time.Time
}

// TaskBoard is the v2 engine: one gitsession.Conn, per-repo write mutexes and fact caches.
type TaskBoard struct {
	deps TaskBoardDeps
	// sessionOps holds each live headless session's op until its outcome lands.
	sessionOps sessionOps
	conn       *gitsession.Conn
	checker    *rebaseChecker
	ctx        context.Context
	cancel     context.CancelFunc

	// taskFiles holds each task branch worktree's file session, keyed by branch row id.
	taskFiles *codeworkspace.Registry
	filesWin  filesWindows

	importMu sync.Mutex // serializes repo imports
	queueMu  sync.Mutex // serializes queue-link and base writes with their cycle check
	// rebaseStarts holds each repo's start mutex: one rebase starts per repo at a time.
	rebaseStarts sync.Map
	// mergeGrants holds each task's mergeGrant, keyed by task id.
	mergeGrants sync.Map
	// afterImport is a test hook run after each scanned repo import.
	afterImport func(codeRepoID string)
	folderWMu   sync.Mutex
	folderW     map[string]*folderWatcher
	// watches holds folder watchers of tasks with a live agent grant.
	// seededLogs marks the branches whose setup log holds a host seed that the next setup keeps.
	seededLogs sync.Map
	watchMu    sync.Mutex
	watches    map[string]*taskWatch
	grants     map[string]int // live Space grants per task, watched or not
	idle       *idleWatch     // watches task folders no agent watches
	watchWG    sync.WaitGroup // final passes of stopped watchers
	stopFlowW  func()
	stopStepsW func()
	wfTimer    *time.Timer
	startOnce  sync.Once

	mu      sync.Mutex
	repoMus map[string]*sync.Mutex
	// tailRunning counts Refresh tails per repo; the board shows such a repo updating.
	tailRunning    map[string]int
	remoteSlots    map[string]chan struct{}
	sandboxTargets sync.Map
	// agentRebase holds rowID to the target of an exec rebase stopped on conflicts; a restart drops
	// it, and state branch.base records the base then.
	agentRebase  sync.Map
	byGitRepoID  map[string]string // gitclient RepoID to codeRepoID, set on open
	gitRepoIDOf  map[string]string // codeRepoID to gitclient RepoID
	caches       map[string]*repoCaches
	rebase       map[string]*rebaseCache
	boardTimer   *time.Timer
	recon        reconSched   // debounced reconcile per repo
	nextWT       sync.Map     // fresh folder offered per worktree parent dir
	boardSched   boardChanges // changes the debounced scheduleBoard timer will announce
	bcache       boardCache
	artHost      artifactHost // last host kind per repo; Artifacts confirm jobs
	repoCfg      repoConfigCache
	facts        boardFacts
	wfMemo       *ttlcache.Cache[string, wfMemoEntry]
	ops          singleflight.Group // identical in-flight operations join
	refreshTails sync.WaitGroup     // background tails of Refresh calls
	history      historyMemo
	updates      *updateWatcher

	files *detailsFiles // nil without FilesDir and TaskFiles

	panelEdits panelEdits // pending panel edits per task

	restore restoreOffer // agents a restart cut, offered once per boot
	adopted adoptedRuns  // headless runs the runner kept through the quit, followed from Recover

	runMu            sync.Mutex                 // guards live, setupLive, archiving, taskMus, finishes, stepMsgs
	live             map[string]*liveRun        // by run id
	tuiGrants        map[string]tuiBinding      // by TUI record id; launch's MCP grant
	tuiSandbox       map[string]*liveTUISandbox // by TUI record id
	setupLive        map[string]*liveRun        // by branch id; running prepare script
	archiving        map[string]int             // archives in progress per task; blocks launches
	taskMus          map[string]*sync.Mutex     // per task: serializes run transitions
	envScriptMus     sync.Map                   // one env-script pass per repo
	finishes         map[string]agentmcp.Finish // last finish_step call per run id
	claims           map[string]string          // smart script working in a branch's worktree
	recoveredRebases []model.AdeRun             // rebase runs Recover interrupted
	stepMsgs         map[string]string          // edited Run dialog message per task and step
	agent            *agentmcp.Server
	taskReqs         taskRequests   // open orchestrator create_task requests
	stateFiles       stateFiles     // state.yaml writers
	runNotes         runNotes       // held while an MCP call waits
	wg               sync.WaitGroup // background setups and runs; Close waits
	busy             atomic.Int64   // tracked tasks in flight, for Idle
	closeMu          sync.Mutex     // orders goTracked's wg.Add before Close's wg.Wait
	closed           bool
}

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
		deps.Approvals.Register(approvals.KindTaskCreate, taskCreateOwner{b})
		deps.Approvals.Register(approvals.KindDetailsEdit, detailsOwner{b})
	}
	b.agent = agentmcp.NewServer(agentmcp.Options{Dir: deps.AgentDir, OnFinish: b.recordFinish, Space: b, Review: b, SandboxGit: b, Git: b, Orchestrator: b, Prompts: b.prompts(), OnToolCall: b.mcpRecorder, Store: deps.GrantStore, Provider: b.grantProvider})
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
	b.initDetails()
	return b
}

// track registers a background task; false once Close ran. The caller owes untrack.
func (b *TaskBoard) track() bool {
	b.closeMu.Lock()
	defer b.closeMu.Unlock()
	if b.closed {
		return false
	}
	b.busy.Add(1)
	b.wg.Add(1)
	return true
}

func (b *TaskBoard) untrack() {
	b.busy.Add(-1)
	b.wg.Done()
}

// Idle reports that no tracked background task runs and no board push waits for its window, so
// every effect of the calls made so far has been pushed. A caller that must observe a quiet board
// polls it instead of sleeping.
func (b *TaskBoard) Idle() bool {
	if b.busy.Load() != 0 {
		return false
	}
	c := &b.bcache
	c.pushMu.Lock()
	defer c.pushMu.Unlock()
	return c.pushTimer == nil && !c.push.any
}

// runTracked runs fn on the caller's goroutine unless Close ran; Close waits for it.
func (b *TaskBoard) runTracked(fn func()) {
	if !b.track() {
		return
	}
	defer b.untrack()
	fn()
}

// goTracked runs fn in the background; Close waits for it.
func (b *TaskBoard) goTracked(fn func()) {
	if !b.track() {
		return
	}
	go func() {
		defer b.untrack()
		fn()
	}()
}

// Close stops pending work and releases the Conn.
func (b *TaskBoard) Close() {
	b.cancel()
	b.closeMu.Lock()
	b.closed = true
	b.closeMu.Unlock()
	b.abandonAllTaskRequests()
	// Stop MCP first: a late finish_step must not start work after wg.Wait.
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

// checkDone is the conflict checker's done hook; repoID may be a pairRepoID.
func (b *TaskBoard) checkDone(repoID string) {
	b.repoMoved(strings.TrimPrefix(repoID, pairRepoID("")))
	b.scheduleBoard()
}

// scheduleBoard debounces board invalidations.
func (b *TaskBoard) scheduleBoard() { b.scheduleBoardWith(allChanged) }

// scheduleBoardWith is scheduleBoard for a change of known scope; merged scopes announce together.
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

func (b *TaskBoard) rebaseStartMu(codeRepoID string) *sync.Mutex {
	m, _ := b.rebaseStarts.LoadOrStore(codeRepoID, &sync.Mutex{})
	return m.(*sync.Mutex)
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

// openRepo opens the code repo's root on the board's Conn.
func (b *TaskBoard) openRepo(ctx context.Context, codeRepoID string) (*gitsession.RepoEntry, error) {
	b.mu.Lock()
	gitID, known := b.gitRepoIDOf[codeRepoID]
	b.mu.Unlock()
	if known {
		if entry, ok := b.conn.Entry(gitID); ok {
			// Entry bakes git.gitPath at open; tooOld still reads, only checks fail.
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

// buildBoard assembles the Board snapshot; a conflict-check miss reports `checking`, never blocks.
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

// writeBoardMarks persists computed marks off the build path to spare the next build.
func (b *TaskBoard) writeBoardMarks(w model.AdeBranchFactWrites, marks []model.AdeBranchMark) {
	if len(w.HadCommits) == 0 && len(w.Recounted) == 0 && len(w.Merged) == 0 && len(w.Unmerged) == 0 && len(marks) == 0 {
		return
	}
	b.goTracked(func() {
		ok, changed := true, false
		n, err := b.deps.Tasks.MarkBranchFacts(w)
		if err != nil {
			slog.Warn("ade board: mark branch facts", "scope", "ade", "err", err)
			ok = false
		}
		changed = n > 0
		for _, m := range marks {
			if b.deps.Facts == nil {
				break
			}
			if err := b.deps.Facts.UpsertMark(m); err != nil {
				slog.Warn("ade board: save mark", "scope", "ade", "branch", m.BranchID, "err", err)
				ok = false
				continue
			}
			changed = true
		}
		// Rows that already held these facts (a racing build wrote them) change nothing to show.
		if ok && changed {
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
		b.applyHandovers(&wt, d.handovers[t.ID], d.branches)
		tasks = append(tasks, wt)
	}
	b.badgeTasks(tasks)
	b.applyParents(tasks)

	plan := adewire.Plan{Day: map[string]string{}, Order: make([]string, 0, len(d.tasks)), QueuedAfter: map[string]string{}, Unpushed: map[string]bool{}, Backlog: []string{}}
	live := make(map[string]bool, len(d.tasks))
	for _, t := range d.tasks {
		live[t.ID] = true
	}
	planIDs := make([]string, len(d.plan))
	for i, p := range d.plan {
		planIDs[i] = p.TaskID
	}
	plan.Rev = repos.PlanRev(planIDs)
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
			st.Updating = true // merge and conflict checks still run
		}
		states = append(states, st)
	}

	autofetch := 0
	if b.deps.AutofetchMinutes != nil {
		autofetch = b.deps.AutofetchMinutes()
	}
	return adewire.Board{
		Tasks: tasks, Statuses: toWireStatuses(d.statuses), StatusDefaults: toWireDefaults(d.defaults), Branches: branches, Plan: plan, Pairs: pairs,
		Repos: states, WorktreeBasePath: WorktreesBase(b.deps.HomeDir), AutofetchMinutes: autofetch,
	}
}

func (b *TaskBoard) toWireTask(t model.AdeTask, branchIDs []string, runs []model.AdeRun, reviews map[string]model.AdeReview) adewire.Task {
	out := adewire.Task{
		ID: t.ID, Kind: t.Kind, Title: t.Title, Owner: t.Owner, HostURL: t.HostURL, HostLink: b.hostLink(t.HostURL), WorkflowID: t.WorkflowID,
		EntryStepID: t.EntryStepID, Since: map[string]int{}, Est: t.Est, Color: t.Color, CreatedAt: t.CreatedAt,
		StatusID: t.StatusID, StatusBy: t.StatusBy, StatusStep: t.StatusStep, ParentID: t.ParentID, HostID: t.HostID,
		BranchIDs: make([]string, 0, len(branchIDs)), Runs: make([]adewire.Run, 0, len(runs)),
		HandoverDrafts: []adewire.Handover{},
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

// indexRuns builds once what wireTaskRuns would rescan per run.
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

// ChangeRequests resolves each created branch's change request and each used repo's host status.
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
	_ = g.Wait() // failures report kind "unavailable", not an error
	for _, id := range repoIDs {
		out.Repos = append(out.Repos, rows[id])
	}
	return out, nil
}

// resolveRepoHost looks up host and change requests; kind is the last failing branch's non-ok kind.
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
	// Merged in branch order: the reported kind is the last failing branch's.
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

// Refresh fetches repos (none: every live one), returns once facts are computed; checks finish
// later.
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
	// Checks and tracked updates finish after return; the final push carries them.
	if started {
		b.refreshTails.Add(1)
		go func() {
			defer b.untrack()
			defer b.refreshTails.Done()
			b.runRefreshTails(tails)
		}()
	}
	return adewire.RefreshResult{Repos: rows}, nil
}

// WaitRefreshTails blocks until every Refresh tail has finished and pushed the board.
func (b *TaskBoard) WaitRefreshTails() { b.refreshTails.Wait() }

// refreshTailJob is one repo's Refresh tail; fn is nil when its refresh failed.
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
	b.notifyBoard() // repos stay updating until the tracked pass ends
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

// refreshRepo fetches a repo; its tail (nil on failure) runs in the background.
func (b *TaskBoard) refreshRepo(ctx context.Context, id string) (out adewire.RepoRefresh, tail func(context.Context)) {
	// Scripts run outside the mutex so a slow one cannot delay the fetch.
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
	if _, err := b.deps.Tasks.MarkBranchFacts(model.AdeBranchFactWrites{HadCommits: facts.hadCommits, Recounted: facts.recounted, Merged: facts.merged, Unmerged: facts.unmerged}); err != nil {
		return refreshFailure(id, err), nil
	}
	return out, func(tctx context.Context) { b.refreshTail(tctx, id, f.entry, mine, facts) }
}

// refreshFetch is refreshRepo's locked part: nil, nil once the fetch error went to out.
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
	// Slot before repoMutex: a queued fetch waits without the repo lock.
	if _, ok := entry.DefaultRemote(ctx); ok {
		slotCtx, release, err := b.holdRemoteSlot(ctx, id)
		if err != nil {
			return fail(err)
		}
		defer release()
		ctx = slotCtx
	}
	// The before-fetch reads hold the repo lock; the fetch itself runs after it drops.
	before, err := b.readBefore(ctx, id, entry)
	if err != nil {
		return fail(err)
	}
	remote, hasRemote := before.remote, before.hasRemote
	beforeTips := make(map[string]string, len(before.inv))
	for _, r := range before.inv {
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
	return &refreshFetched{entry: entry, remote: remote, hasRemote: hasRemote, beforeTips: beforeTips, marksBefore: before.marks}, nil
}

// refreshBefore is what readBefore reads under the repo lock, ahead of the fetch.
type refreshBefore struct {
	remote    string
	hasRemote bool
	inv       []porcelain.InventoryRef
	marks     map[string]model.AdeBranchMark
}

// readBefore reads the repo's branch inventory and marks under the repo lock.
func (b *TaskBoard) readBefore(ctx context.Context, id string, entry *gitsession.RepoEntry) (out refreshBefore, err error) {
	mu := b.repoMutex(id)
	mu.Lock()
	defer mu.Unlock()
	out.remote, out.hasRemote = entry.DefaultRemote(ctx)
	if out.inv, err = entry.BranchInventory(ctx); err != nil {
		return refreshBefore{}, err
	}
	out.marks, err = b.marksOfRepo(id)
	return out, err
}

// refreshTail marks PR-merged branches and queues the conflict checks of the branches left.
func (b *TaskBoard) refreshTail(ctx context.Context, id string, entry *gitsession.RepoEntry, mine []model.AdeTaskBranch, facts *repoResult) {
	prMerged := b.checkPrMerges(ctx, entry, mine, facts)
	if len(prMerged) > 0 {
		if _, err := b.deps.Tasks.MarkBranchFacts(model.AdeBranchFactWrites{Merged: prMerged}); err != nil {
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

// checkPrMerges finds squash and rebase merges: a merged PR head equal to or above the tip.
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
	_ = g.Wait() // reports disabled/unavailable, never errors
	return merged
}

// countBranchRefsChanged counts created branches plus main whose tip moved across the fetch.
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

// ForcePush pushes one created branch with lease; a refusal returns as the result's error.
func (b *TaskBoard) ForcePush(ctx context.Context, branchID string) (adewire.ForcePushResult, error) {
	return joinOp(ctx, b, opKey("forcePush", branchID), func(ctx context.Context) (adewire.ForcePushResult, error) { return b.forcePush(ctx, branchID) })
}

func (b *TaskBoard) forcePush(ctx context.Context, branchID string) (adewire.ForcePushResult, error) {
	br, err := b.deps.Tasks.GetBranch(branchID)
	if err != nil {
		return adewire.ForcePushResult{}, err
	}
	out := adewire.ForcePushResult{BranchID: branchID}
	refuse := func(err error) (adewire.ForcePushResult, error) {
		out.Error = &adewire.RemoteOpError{Kind: "Unknown", Message: err.Error()}
		return out, nil
	}
	if br.Name == "" {
		out.Error = &adewire.RemoteOpError{Kind: "Unknown", Message: i18n.T("backend.space.ade.branchNotCreated.body", nil)}
		return out, nil
	}
	if err := b.forcePushable(br); err != nil {
		return refuse(err)
	}
	// Slot before repoMutex: a queued push waits without the repo lock.
	ctx, release, err := b.holdRemoteSlot(ctx, br.CodeRepoID)
	if err != nil {
		return refuse(err)
	}
	defer release()
	entry, params, err := b.forcePushPlan(ctx, br)
	if err != nil {
		return refuse(err)
	}
	res, err := b.runRemote(ctx, br.CodeRepoID, entry, params)
	if err != nil {
		return refuse(err)
	}
	out.Error = remoteOpError(res.Error)
	b.notifyBoard()
	return out, nil
}

// forcePushable refuses a branch that is not a live branch of the user's own task, or that a
// rebase or step run holds.
func (b *TaskBoard) forcePushable(br model.AdeTaskBranch) error {
	if err := b.refuseOnHost(br.TaskID, "ForcePush"); err != nil {
		return err
	}
	if err := b.checkNotArchiving(br.TaskID); err != nil {
		return err
	}
	live, err := b.deps.Tasks.BranchesLiveOfTask(br.TaskID)
	if err != nil {
		return err
	}
	if !slices.ContainsFunc(live, func(r model.AdeTaskBranch) bool { return r.ID == br.ID }) {
		return invalid("%s is not on a live task", br.Name)
	}
	if br.Kind != model.AdeBranchKindMine {
		return invalid("only your own branch can be force-pushed")
	}
	if r, err := b.deps.Tasks.RunningRebaseOn(br.ID); err != nil {
		return err
	} else if r != nil {
		return invalid("a rebase is running on %s", br.Name)
	}
	if busy, err := b.deps.Tasks.HasActiveStepRunOn(br.ID); err != nil {
		return err
	} else if busy {
		return invalid("a run is working on %s", br.Name)
	}
	return nil
}

// forcePushPlan preflights the push under the repo lock; the push runs after it drops.
func (b *TaskBoard) forcePushPlan(ctx context.Context, br model.AdeTaskBranch) (*gitsession.RepoEntry, gitsession.RemoteOpParams, error) {
	mu := b.repoMutex(br.CodeRepoID)
	mu.Lock()
	defer mu.Unlock()
	entry, err := b.openRepo(ctx, br.CodeRepoID)
	if err != nil {
		return nil, gitsession.RemoteOpParams{}, err
	}
	remote := forcePushRemote(ctx, entry, br.Name)
	pf, err := entry.PushPreflight(ctx, remote, br.Name)
	if err != nil {
		return nil, gitsession.RemoteOpParams{}, err
	}
	return entry, gitsession.RemoteOpParams{Kind: "forcePush", Remote: remote, Branch: br.Name, ExpectedRemoteTip: pf.RemoteTip}, nil
}

// lastFetchAt reads the worktree's own FETCH_HEAD; git writes it per linked worktree.
func lastFetchAt(entry *gitsession.RepoEntry) *int64 {
	info, err := fileservice.Host().Stat(filepath.Join(entry.Summary.GitDir, "FETCH_HEAD"))
	if err != nil {
		return nil
	}
	v := info.ModTime.UnixMilli()
	return &v
}

// applyParents names each child's orchestrator and archived state, even if the parent is off-board.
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
