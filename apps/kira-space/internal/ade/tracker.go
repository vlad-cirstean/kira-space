// Package ade is the ADE engine: task board, run engine and Claude Code session tracker.
// It never imports internal/bridge (layering_test.go); bridge/adetask.go exposes it.
package ade

import (
	"context"
	"errors"
	"fmt"
	"hash/fnv"
	"log/slog"
	"os"
	"slices"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/terminal"
	"github.com/kirathecat/kira-studio/packages/theme/src/i18n"
)

// defaultGrace and defaultPendingTTL are the zero-value defaults NewTracker applies.
const (
	defaultGrace      = 30 * time.Second
	defaultPendingTTL = 2 * time.Minute
	// launchGuardWindow covers a double-click and the terminal mount round trip, not an abandoned launch.
	launchGuardWindow = 10 * time.Second
)

// Sentinel errors from Prepare, Compose and Send; bridge/adetask.go maps each to an invalid-input error.
var (
	ErrSessionNotFound   = errors.New("ade: session not found")
	ErrSessionWrongTask  = errors.New("ade: session belongs to another task")
	ErrSessionRunning    = errors.New("ade: session is already running")
	ErrSessionNotRunning = errors.New("ade: session is not running")
	ErrCommandMismatch   = errors.New("ade: composed command does not match the prepared command")
	// ErrResumeCwdNotDir: a resume's recorded cwd exists but is a file, not a directory.
	ErrResumeCwdNotDir = errors.New("ade: resume cwd exists and is not a directory")
)

// TrackerDeps holds the seams Tracker needs; tests fake each one.
type TrackerDeps struct {
	Store         *repos.AdeSessionsRepo
	LiveAgents    func() []terminal.AgentSession
	WriteTerminal func(terminalID string, data []byte) error
	Now           func() time.Time
	// OnChange fires when a persisted record's state changes (new or revived session, stop,
	// agent_session_id update after /clear). Never called with the lock held.
	OnChange func()
	// OnStopped receives a record id after Reconcile marks it stopped; the v2 engine releases
	// per-session state. Never called with the lock held.
	OnStopped func(recordID string)
	// OnAgentStarted receives a record id and its shell pid once the terminal spawned; the task
	// board starts a sandbox watch. Never called with the lock held.
	OnAgentStarted func(recordID string, pid int)
	// OnStarted receives the task id of a new task-level session record. Never called with the lock held.
	OnStarted func(taskID string)
	// Grace and PendingTTL default to defaultGrace and defaultPendingTTL when zero; tests shorten Grace.
	Grace      time.Duration
	PendingTTL time.Duration
	// Agent resolves the provider of a new launch.
	Agent harness.Selector
	// Ops and OpSubject, when set, record session stops; the task board attaches them at construction.
	Ops       *oplog.Log
	OpSubject func(taskID string) string
	// AgentBin defaults to the provider's CLI name. Test seam: a login-shell PATH resolves bare
	// "claude" ahead of a prepended fake.
	AgentBin string
	// ContextFile returns the path of the agent context for a launch, "" for none; nil = none.
	ContextFile func() (string, error)
}

// pendingIntent is one Prepare call's record, keyed by terminalId and consumed once by Compose.
type pendingIntent struct {
	RecordID                          string
	AgentSessionID                    string
	Cwd                               string
	Env                               []string // the launch's own env; Compose returns it ahead of the hooks'
	Command                           string   // the exact base command Prepare returned; Compose refuses a mismatch
	Message                           string
	Resume                            bool
	CreatedAt                         time.Time
	TaskID, BranchID, StepID, Resumes string
	Purpose                           string
	// Provider is the id of the provider that composed Command; its listener hooks the launch.
	Provider string
	// ConfigFile is the Kira-written provider config file the listener extends in place; "" = none.
	ConfigFile string
	// AddDirs are the launch's extra dirs; the hooks listener grants them through its settings.
	AddDirs []string
	// Op is the session op Prepare was given; Compose ends it ok, an expired intent ends it as an error.
	Op *oplog.Op
}

// PrepareArgs is Prepare's argument. TaskID is required; BranchID "" means task level. Cwd is an
// absolute existing directory.
type PrepareArgs struct {
	Cwd string
	// Resume is "" for a new session, or an existing ade_sessions.id to resume.
	Resume  string
	Message string
	// Provider is the provider the launch runs under; empty means the active one. Ignored when Resume is set.
	Provider string
	// Resumes is the agent session id a new record continues; AddDirs, MCPConfig and AllowedTools
	// extend the base command.
	TaskID, BranchID, StepID, Resumes string
	AddDirs                           []string
	MCPConfig                         string
	AllowedTools                      []string
	// Purpose is "" or model.AdeSessionPurposeReview for the task's review agent.
	Purpose string
	// Settings are the step's stage settings per provider id; nil = provider defaults.
	Settings map[string]map[string]string
	// Op is the op-log entry for this launch; nil records nothing.
	Op *oplog.Op
	// App is the app's agent settings rendered for this launch; nil = none.
	App *harness.AppConfig
	// Hermetic and IsolationDir: hermetic mode and the Kira-owned dir a provider's Isolator prepared; "" = none.
	Hermetic     bool
	IsolationDir string
	// RecordID presets the new record's id when Resume is ""; "" mints one.
	RecordID string
	// Sandbox wraps the agent, Env adds to the launch env and DisallowedTools are denied; zero = unconfined.
	Sandbox         *harness.SandboxExec
	Env             []string
	DisallowedTools []string
	// ContextFile is the agent context path the caller already resolved; "" = look it up.
	ContextFile string
}

// PrepareResult is Prepare's return. SessionID is the agent session id, stable across Compose but not
// /clear; Command is the base launch without hooks or prompt.
type PrepareResult struct {
	TerminalID string
	// RecordID is the ade_sessions row id (what Send and FocusSession take); SessionID is the agent session id.
	RecordID  string
	SessionID string
	Command   string
	Cwd       string
}

// Tracker tracks agent sessions: one instance shared by BoundService.ComposeAgent, Registry.OnChange,
// the hooks hub and AdeTaskService.
type Tracker struct {
	deps TrackerDeps

	mu sync.Mutex
	// pending: terminalId -> intent, from Prepare, consumed by Compose, pruned after PendingTTL.
	pending map[string]pendingIntent
	// live and byRecord are two directions of one relationship, kept in sync under mu.
	live     map[string]string // terminalId -> recordId
	byRecord map[string]string // recordId -> terminalId
	// spawnedAt is Compose's grace-window clock: a Reconcile racing the spawn must not stop a record that just started.
	spawnedAt map[string]time.Time
	// lastActive is the activity clock every hook event bumps; flushed on Stop, SessionEnd, a grace-timeout
	// stop and Close, not per event (one DB write per tool call).
	lastActive map[string]int64
	// agentSessionID caches each record's agent session id so HandleEvent spots a /clear without a DB read.
	agentSessionID map[string]string
	// background is each record's task count from its last Stop or SubagentStop; wake marks a turn that
	// armed a self-wake. Memory only: PTYs die with the app.
	background map[string]int
	wake       map[string]bool
	// fresh marks records Compose inserted (not resumed), so Abort deletes rather than stops them.
	fresh map[string]bool
	// turn is each record's busy/idle state from hook events, memory only; missing means turnUnknown.
	turn map[string]turnState
	// tools holds started, unended tool calls per record; MarkQuit counts an open call as work.
	tools map[string]openTools

	hooks func(provider, terminalID, cwd, command, configFile string, addDirs []string) (string, []string, error)

	// graceTimers are Compose's pending Reconcile timers, stopped by Close; graceWG waits for a running callback.
	graceTimers map[string]*time.Timer
	graceWG     sync.WaitGroup
	closed      bool
	// learning marks records with a background learnSessionID in flight; learnWG lets Close wait.
	learning map[string]bool
	learnWG  sync.WaitGroup
	// learnCwd stripes learnSessionID by cwd hash: one at a time per cwd; two cwds on a stripe wait for each other.
	learnCwd [learnStripes]sync.Mutex
}

const learnStripes = 64

// learnLock returns the stripe mutex of a cwd.
func (t *Tracker) learnLock(cwd string) *sync.Mutex {
	h := fnv.New32a()
	_, _ = h.Write([]byte(cwd))
	return &t.learnCwd[h.Sum32()%learnStripes]
}

// NewTracker applies TrackerDeps defaults. TaskBoard.Recover reconciles rows from a previous process life.
func NewTracker(deps TrackerDeps) *Tracker {
	if deps.Grace <= 0 {
		deps.Grace = defaultGrace
	}
	if deps.Now == nil {
		deps.Now = time.Now
	}
	if deps.PendingTTL <= 0 {
		deps.PendingTTL = defaultPendingTTL
	}
	return &Tracker{
		deps:           deps,
		pending:        map[string]pendingIntent{},
		live:           map[string]string{},
		byRecord:       map[string]string{},
		spawnedAt:      map[string]time.Time{},
		lastActive:     map[string]int64{},
		agentSessionID: map[string]string{},
		background:     map[string]int{},
		wake:           map[string]bool{},
		fresh:          map[string]bool{},
		turn:           map[string]turnState{},
		tools:          map[string]openTools{},
		graceTimers:    map[string]*time.Timer{},
		learning:       map[string]bool{},
	}
}

// SetStartedHandler installs TrackerDeps.OnStarted after construction, like SetStoppedHandler.
func (t *Tracker) SetStartedHandler(fn func(taskID string)) {
	t.mu.Lock()
	defer t.mu.Unlock()
	t.deps.OnStarted = fn
}

// SetAgentStartedHandler installs TrackerDeps.OnAgentStarted after construction.
func (t *Tracker) SetAgentStartedHandler(fn func(recordID string, pid int)) {
	t.mu.Lock()
	defer t.mu.Unlock()
	t.deps.OnAgentStarted = fn
}

// OnAgentStarted reports a composed launch's shell pid to the handler, keyed by record.
func (t *Tracker) OnAgentStarted(terminalID string, pid int) {
	t.mu.Lock()
	recordID, ok := t.live[terminalID]
	fn := t.deps.OnAgentStarted
	t.mu.Unlock()
	if ok && fn != nil {
		fn(recordID, pid)
	}
}

// SetStoppedHandler installs TrackerDeps.OnStopped; the v2 engine is built after the tracker. Call before any window exists.
func (t *Tracker) SetStoppedHandler(fn func(recordID string)) {
	t.mu.Lock()
	defer t.mu.Unlock()
	t.deps.OnStopped = fn
}

// SetHooks installs the launch-composition callback; call once before any window exists.
func (t *Tracker) SetHooks(fn func(provider, terminalID, cwd, command, configFile string, addDirs []string) (string, []string, error)) {
	t.mu.Lock()
	defer t.mu.Unlock()
	t.hooks = fn
}

func (t *Tracker) hooksFn() func(string, string, string, string, string, []string) (string, []string, error) {
	t.mu.Lock()
	defer t.mu.Unlock()
	return t.hooks
}

// pruneExpiredPendingLocked drops intents older than PendingTTL (mu held) so abandoned launches
// do not accumulate. It returns their record ids for releaseExpired.
func (t *Tracker) pruneExpiredPendingLocked(now time.Time) []string {
	var expired []string
	for id, intent := range t.pending {
		if now.Sub(intent.CreatedAt) > t.deps.PendingTTL {
			delete(t.pending, id)
			expired = append(expired, intent.RecordID)
			intent.Op.Finish(oplog.StatusError, opTerminalLost)
		}
	}
	return expired
}

// releaseExpired tells OnStopped about intents that never composed, so per-session state a launch
// registered (an agent MCP grant) goes with them. mu must not be held.
func (t *Tracker) releaseExpired(recordIDs []string) {
	if len(recordIDs) == 0 {
		return
	}
	t.mu.Lock()
	onStopped := t.deps.OnStopped
	t.mu.Unlock()
	if onStopped == nil {
		return
	}
	for _, id := range recordIDs {
		onStopped(id)
	}
}

// Prepare validates a launch request, mints a terminalId and records a pending intent for Compose.
func (t *Tracker) Prepare(args PrepareArgs) (PrepareResult, error) {
	if args.TaskID == "" {
		return PrepareResult{}, fmt.Errorf("%w: taskId is required", ErrInvalidInput)
	}
	agent := t.deps.Agent.Active()
	now := t.deps.Now()

	var recordID, agentSessionID, cwd string
	if args.Resume == "" {
		recordID = cmpNonEmpty(args.RecordID, ids.NewID())
		agentSessionID = ids.NewID()
		if args.Resumes != "" {
			agentSessionID = args.Resumes
		}
		cwd = args.Cwd
		if args.Provider != "" {
			var err error
			if agent, err = t.deps.Agent.For(args.Provider); err != nil {
				return PrepareResult{}, err
			}
		}
	} else {
		var err error
		if recordID, agentSessionID, cwd, agent, err = t.resumeTarget(args); err != nil {
			return PrepareResult{}, err
		}
	}

	if _, err := agent.Locate(context.Background(), t.deps.AgentBin); err != nil {
		return PrepareResult{}, err
	}
	agentBin := cmpNonEmpty(t.deps.AgentBin, agent.Command())
	contextFile := args.ContextFile
	if contextFile == "" && t.deps.ContextFile != nil {
		var err error
		if contextFile, err = t.deps.ContextFile(); err != nil {
			return PrepareResult{}, ipcerr.InternalErr(err)
		}
	}
	launch := agent.InteractiveCommand(harness.InteractiveSpec{
		Bin: agentBin, SessionID: agentSessionID, Resume: args.Resume != "" || args.Resumes != "",
		AddDirs: args.AddDirs, MCPConfig: args.MCPConfig, AllowedTools: args.AllowedTools,
		Stage: stageValues(args.Settings, agent), ContextFile: contextFile, App: args.App,
		Hermetic: args.Hermetic, IsolationDir: args.IsolationDir,
		Sandbox: args.Sandbox, DisallowedTools: args.DisallowedTools,
	})
	launch.Env = append(launch.Env, args.Env...)
	command, agentSessionID := launch.Command, launch.SessionID

	terminalID := ids.NewID()
	intent := pendingIntent{
		RecordID: recordID, AgentSessionID: agentSessionID, Env: launch.Env, ConfigFile: launch.ConfigFile, AddDirs: launch.AddDirs, Cwd: cwd, Command: command, Message: args.Message,
		Resume: args.Resume != "", CreatedAt: now,
		TaskID: args.TaskID, BranchID: args.BranchID, StepID: args.StepID, Resumes: args.Resumes, Purpose: args.Purpose,
		Provider: agent.ID(), Op: args.Op,
	}

	t.mu.Lock()
	expired := t.pruneExpiredPendingLocked(now)
	if intent.Resume {
		if _, held := t.byRecord[recordID]; held {
			t.mu.Unlock()
			t.releaseExpired(expired)
			return PrepareResult{}, ErrSessionRunning
		}
		// A retry supersedes an abandoned launch; Compose guards the real double-resume race.
		for id, p := range t.pending {
			if p.RecordID == recordID {
				delete(t.pending, id)
			}
		}
	}
	t.pending[terminalID] = intent
	t.mu.Unlock()
	t.releaseExpired(expired)
	time.AfterFunc(t.deps.PendingTTL, func() { t.expirePending(terminalID) })

	return PrepareResult{TerminalID: terminalID, RecordID: recordID, SessionID: agentSessionID, Command: command, Cwd: cwd}, nil
}

// resumeTarget validates a resume request and returns the recorded session, cwd and provider.
func (t *Tracker) resumeTarget(args PrepareArgs) (recordID, agentSessionID, cwd string, agent harness.Provider, err error) {
	existing, err := t.deps.Store.Get(args.Resume)
	if err != nil {
		return "", "", "", nil, fmt.Errorf("ade: prepare: resume lookup: %w", err)
	}
	if existing == nil {
		return "", "", "", nil, ErrSessionNotFound
	}
	if existing.TaskID != args.TaskID {
		return "", "", "", nil, ErrSessionWrongTask
	}
	if existing.State != model.AdeSessionStateStopped {
		return "", "", "", nil, ErrSessionRunning
	}
	recordID = existing.ID
	agentSessionID = existing.AgentSessionID
	if agent, err = t.deps.Agent.For(existing.Provider); err != nil {
		return "", "", "", nil, err
	}
	// Resume always uses the recorded cwd, never args.Cwd — a session must not appear to resume
	// somewhere it never ran. A missing directory is an error.
	if info, err := fileservice.Host().Stat(existing.Cwd); err != nil {
		if !os.IsNotExist(err) {
			return "", "", "", nil, fmt.Errorf("ade: prepare: stat resume cwd: %w", err)
		}
		return "", "", "", nil, fmt.Errorf("%w: %s no longer exists", ErrInvalidInput, existing.Cwd)
	} else if !info.Dir {
		return "", "", "", nil, ErrResumeCwdNotDir
	}
	cwd = existing.Cwd
	if agentSessionID == "" {
		if agentSessionID, err = t.learnSessionID(existing.ID); err != nil {
			return "", "", "", nil, err
		}
		if agentSessionID == "" {
			return "", "", "", nil, errSessionIDUnknown()
		}
	}
	return recordID, agentSessionID, cwd, agent, nil
}

// errSessionIDUnknown refuses a resume of a session whose agent has not reported its id.
func errSessionIDUnknown() error {
	return invalid("%s", i18n.T("backend.space.ade.sessionIdUnknown.body", nil))
}

// locateTimeout bounds one FindSession call.
const locateTimeout = 10 * time.Second

// learnSessionID returns the stored agent session id of recordID.
func (t *Tracker) learnSessionID(recordID string) (string, error) {
	rec, err := t.deps.Store.Get(recordID)
	if err != nil {
		return "", fmt.Errorf("ade: learn session id: %w", err)
	}
	if rec == nil {
		return "", ErrSessionNotFound
	}
	if rec.AgentSessionID != "" {
		return rec.AgentSessionID, nil
	}
	agent, err := t.deps.Agent.For(rec.Provider)
	if err != nil {
		return "", err
	}
	loc, ok := agent.(harness.SessionLocator)
	if !ok {
		return "", nil
	}
	// One learner per cwd at a time: two records of one cwd that read the taken ids before either
	// stored its own could both pick the same single candidate.
	mu := t.learnLock(rec.Cwd)
	mu.Lock()
	defer mu.Unlock()
	ctx, cancel := context.WithTimeout(context.Background(), locateTimeout)
	defer cancel()
	taken, err := t.deps.Store.AgentSessionIDsExcept(recordID)
	if err != nil {
		return "", fmt.Errorf("ade: learn session id: %w", err)
	}
	id, err := loc.FindSession(ctx, harness.SessionQuery{Cwd: rec.Cwd, Since: time.UnixMilli(rec.StartedAt), Exclude: taken})
	if err != nil {
		slog.Warn("ade: find agent session", "scope", "ade", "recordId", recordID, "err", err)
		return "", nil
	}
	if !harness.ValidSessionID(id) {
		return "", nil
	}
	if err := t.deps.Store.SetAgentSessionID(recordID, id); err != nil {
		return "", fmt.Errorf("ade: learn session id: %w", err)
	}
	return id, nil
}

// learnAsync runs learnSessionID in the background for records that just stopped, best effort. A
// provider's FindSession can take seconds, so Stop and Reconcile never wait for it.
func (t *Tracker) learnAsync(recordIDs ...string) {
	for _, id := range recordIDs {
		t.mu.Lock()
		if t.closed || t.learning[id] {
			t.mu.Unlock()
			continue
		}
		t.learning[id] = true
		t.learnWG.Add(1)
		t.mu.Unlock()
		go t.learnOne(id)
	}
}

func (t *Tracker) learnOne(id string) {
	defer t.learnWG.Done()
	defer func() {
		t.mu.Lock()
		delete(t.learning, id)
		t.mu.Unlock()
	}()
	before := ""
	if rec, err := t.deps.Store.Get(id); err == nil && rec != nil {
		before = rec.AgentSessionID
	}
	learned, err := t.learnSessionID(id)
	if err != nil {
		slog.Warn("ade: learn session id", "scope", "ade", "recordId", id, "err", err)
		return
	}
	if before == "" && learned != "" && t.deps.OnChange != nil {
		t.deps.OnChange()
	}
}

// expirePending releases an intent that never composed within PendingTTL, so an abandoned launch's
// grant does not wait for the next Prepare to be pruned.
func (t *Tracker) expirePending(terminalID string) {
	t.mu.Lock()
	intent, ok := t.pending[terminalID]
	if ok {
		delete(t.pending, terminalID)
	}
	closed := t.closed
	t.mu.Unlock()
	if ok {
		intent.Op.Finish(oplog.StatusError, opTerminalLost)
	}
	if ok && !closed {
		t.releaseExpired([]string{intent.RecordID})
	}
}

// hasPending reports whether a launch matching the filter was prepared within launchGuardWindow and
// still awaits its Compose; an older one is presumed abandoned and lets a retry through.
func (t *Tracker) hasPending(match func(pendingIntent) bool) bool {
	t.mu.Lock()
	now := t.deps.Now()
	expired := t.pruneExpiredPendingLocked(now)
	found := false
	for _, p := range t.pending {
		if now.Sub(p.CreatedAt) <= launchGuardWindow && match(p) {
			found = true
			break
		}
	}
	t.mu.Unlock()
	t.releaseExpired(expired)
	return found
}

// Compose is BoundService.ComposeAgent's target, called by terminal.Open for every agent launch.
// No intent for terminalID means hooks-only composition and no record.
func (t *Tracker) Compose(terminalID, cwd, command string) (_ string, _ []string, composeErr error) {
	t.mu.Lock()
	intent, ok := t.pending[terminalID]
	if ok {
		delete(t.pending, terminalID)
	}
	t.mu.Unlock()

	if !ok {
		hooks := t.hooksFn()
		if hooks == nil {
			return command, nil, nil
		}
		return hooks(t.deps.Agent.Active().ID(), terminalID, cwd, command, "", nil)
	}

	defer func() {
		if composeErr != nil {
			intent.Op.Finish(oplog.StatusError, composeErr.Error())
			return
		}
		intent.Op.Finish(oplog.StatusOK, "")
	}()
	if command != intent.Command {
		return "", nil, ErrCommandMismatch
	}

	// Build the final command first: Open rejects an over-long one after this returns, which would
	// leave a persisted row for a conversation that never ran.
	composed, env := command, slices.Clone(intent.Env)
	if hooks := t.hooksFn(); hooks != nil {
		var hookEnv []string
		var err error
		if composed, hookEnv, err = hooks(intent.Provider, terminalID, cwd, command, intent.ConfigFile, intent.AddDirs); err != nil {
			return "", nil, err
		}
		env = append(env, hookEnv...)
	}
	if intent.Message != "" {
		// The command can end in a variadic flag (--disallowedTools a b), which would swallow the prompt.
		agent, err := t.deps.Agent.For(intent.Provider)
		if err != nil {
			return "", nil, err
		}
		composed = agent.WithPrompt(composed, normalizeMessage(intent.Message))
	}
	if len(composed) > terminal.MaxCommandBytes {
		return "", nil, fmt.Errorf("%w: command is too long", ErrInvalidInput)
	}

	now := t.deps.Now()
	if intent.Resume {
		// Reserve before MarkRunning so two concurrent composes cannot both resume one record;
		// Reconcile ignores it until spawnedAt is set below.
		t.mu.Lock()
		if _, held := t.byRecord[intent.RecordID]; held {
			t.mu.Unlock()
			return "", nil, ErrSessionRunning
		}
		t.byRecord[intent.RecordID] = terminalID
		t.mu.Unlock()
		if err := t.deps.Store.MarkRunning(intent.RecordID, terminalID, now.UnixMilli()); err != nil {
			t.mu.Lock()
			delete(t.byRecord, intent.RecordID)
			t.mu.Unlock()
			return "", nil, fmt.Errorf("ade: compose: %w", err)
		}
	} else {
		rec := model.AdeSession{
			ID: intent.RecordID, AgentSessionID: intent.AgentSessionID, Cwd: intent.Cwd,
			State: model.AdeSessionStateRunning, TerminalID: terminalID,
			StartedAt: now.UnixMilli(), LastActiveAt: now.UnixMilli(),
			Mode: model.AdeSessionModeTUI, TaskID: intent.TaskID, BranchID: intent.BranchID,
			StepID: intent.StepID, Resumes: intent.Resumes, Purpose: intent.Purpose, Provider: intent.Provider,
		}
		if err := t.deps.Store.InsertTUI(rec); err != nil {
			return "", nil, fmt.Errorf("ade: compose: %w", err)
		}
	}

	t.mu.Lock()
	t.live[terminalID] = intent.RecordID
	t.byRecord[intent.RecordID] = terminalID
	t.spawnedAt[intent.RecordID] = now
	t.agentSessionID[intent.RecordID] = intent.AgentSessionID
	if !intent.Resume {
		t.fresh[intent.RecordID] = true
	}
	t.armGraceLocked(intent.RecordID)
	t.mu.Unlock()

	// Grace window: Compose runs before the PTY registers, so a Reconcile racing the spawn
	// (Registry.OnChange fires on open and exit) must not stop a new record.

	if t.deps.OnChange != nil {
		t.deps.OnChange()
	}
	if !intent.Resume && intent.TaskID != "" {
		t.mu.Lock()
		onStarted := t.deps.OnStarted
		t.mu.Unlock()
		if onStarted != nil {
			onStarted(intent.TaskID)
		}
	}

	return composed, env, nil
}

// Abort is BoundService.AbortAgent's target: Open failed after Compose. A fresh record is deleted
// (a resume would fail); a resumed one returns to stopped. No tracked terminal is a no-op.
func (t *Tracker) Abort(terminalID string) {
	t.mu.Lock()
	recordID, ok := t.live[terminalID]
	if !ok {
		t.mu.Unlock()
		return
	}
	fresh := t.fresh[recordID]
	delete(t.live, terminalID)
	delete(t.byRecord, recordID)
	delete(t.spawnedAt, recordID)
	delete(t.lastActive, recordID)
	delete(t.agentSessionID, recordID)
	delete(t.background, recordID)
	delete(t.wake, recordID)
	delete(t.fresh, recordID)
	t.clearTurnLocked(recordID)
	if timer := t.graceTimers[recordID]; timer != nil {
		timer.Stop()
		delete(t.graceTimers, recordID)
	}
	now := t.deps.Now().UnixMilli()
	t.mu.Unlock()
	t.recordSessionEnd(recordID, oplog.TriggerAuto, oplog.StatusError, opTerminalLost)

	var err error
	if fresh {
		err = t.deps.Store.Delete(recordID)
	} else {
		err = t.deps.Store.MarkStopped(recordID, now)
	}
	if err != nil {
		slog.Warn("ade: abort", "scope", "ade", "recordId", recordID, "err", err)
	} else if t.deps.OnChange != nil {
		t.deps.OnChange()
	}
	// Release per-session state (Take over binding, MCP config, token) even when the store write fails.
	t.mu.Lock()
	onStopped := t.deps.OnStopped
	t.mu.Unlock()
	if onStopped != nil {
		onStopped(recordID)
	}
}

// armGraceLocked schedules the Reconcile that follows a record's grace window; mu is held.
func (t *Tracker) armGraceLocked(recordID string) {
	if t.closed {
		return
	}
	if old := t.graceTimers[recordID]; old != nil {
		old.Stop()
	}
	t.graceTimers[recordID] = time.AfterFunc(t.deps.Grace, func() {
		t.mu.Lock()
		if t.closed {
			t.mu.Unlock()
			return
		}
		delete(t.graceTimers, recordID)
		t.graceWG.Add(1)
		t.mu.Unlock()
		defer t.graceWG.Done()
		t.Reconcile()
	})
}

// clearTurnLocked drops a record's turn state. mu is held.
func (t *Tracker) clearTurnLocked(recordID string) {
	delete(t.turn, recordID)
	delete(t.tools, recordID)
}

// forgetLocked drops every in-memory trace of a live record and returns its activity clock (now
// when none was kept); ok is false when no terminal is tracked for it. mu is held.
func (t *Tracker) forgetLocked(recordID string, now time.Time) (lastActive int64, ok bool) {
	terminalID, ok := t.byRecord[recordID]
	if !ok {
		return 0, false
	}
	delete(t.byRecord, recordID)
	delete(t.live, terminalID)
	delete(t.spawnedAt, recordID)
	lastActive, kept := t.lastActive[recordID]
	if kept {
		delete(t.lastActive, recordID)
	} else {
		lastActive = now.UnixMilli()
	}
	delete(t.agentSessionID, recordID)
	delete(t.fresh, recordID)
	t.clearTurnLocked(recordID)
	delete(t.wake, recordID)
	delete(t.background, recordID)
	if timer := t.graceTimers[recordID]; timer != nil {
		timer.Stop()
		delete(t.graceTimers, recordID)
	}
	return lastActive, true
}

// Stop ends a live record now, skipping Reconcile's grace window: its terminal is about to be
// closed on purpose (Restart). ErrSessionNotRunning when no live terminal is tracked for it.
func (t *Tracker) Stop(recordID string) error {
	t.mu.Lock()
	_, tracked := t.byRecord[recordID]
	lastActive, kept := t.lastActive[recordID]
	t.mu.Unlock()
	if !tracked {
		return ErrSessionNotRunning
	}
	if !kept {
		lastActive = t.deps.Now().UnixMilli()
	}
	// Mark before forgetting: a failed write leaves the live terminal tracked, so a retry works.
	if err := t.deps.Store.MarkStopped(recordID, lastActive); err != nil {
		return fmt.Errorf("ade: stop: mark stopped: %w", err)
	}
	t.mu.Lock()
	t.forgetLocked(recordID, t.deps.Now())
	t.mu.Unlock()
	t.learnAsync(recordID)
	t.recordSessionEnd(recordID, oplog.TriggerUser, oplog.StatusOK, "")
	if t.deps.OnChange != nil {
		t.deps.OnChange()
	}
	t.mu.Lock()
	onStopped := t.deps.OnStopped
	t.mu.Unlock()
	if onStopped != nil {
		onStopped(recordID)
	}
	return nil
}

// Reconcile stops tracked records whose terminal is gone and grace elapsed; idempotent, safe from any goroutine.
func (t *Tracker) Reconcile() {
	live := t.deps.LiveAgents()
	liveSet := make(map[string]bool, len(live))
	for _, a := range live {
		liveSet[a.ID] = true
	}

	now := t.deps.Now()
	t.mu.Lock()
	var toStop []string
	for recordID, spawnedAt := range t.spawnedAt {
		terminalID, ok := t.byRecord[recordID]
		if !ok {
			continue
		}
		if liveSet[terminalID] {
			continue
		}
		if now.Sub(spawnedAt) < t.deps.Grace {
			continue
		}
		toStop = append(toStop, recordID)
	}
	flushed := make(map[string]int64, len(toStop))
	for _, recordID := range toStop {
		flushed[recordID], _ = t.forgetLocked(recordID, now)
	}
	t.mu.Unlock()

	var stopped []string
	for _, recordID := range toStop {
		if err := t.deps.Store.MarkStopped(recordID, flushed[recordID]); err != nil {
			slog.Warn("ade: reconcile: mark stopped", "scope", "ade", "recordId", recordID, "err", err)
			continue
		}
		stopped = append(stopped, recordID)
	}
	t.learnAsync(stopped...)
	for _, recordID := range stopped {
		t.recordSessionEnd(recordID, oplog.TriggerAuto, oplog.StatusOK, "")
	}
	if len(stopped) > 0 && t.deps.OnChange != nil {
		t.deps.OnChange()
	}
	t.mu.Lock()
	onStopped := t.deps.OnStopped
	t.mu.Unlock()
	if onStopped != nil {
		for _, recordID := range stopped {
			onStopped(recordID)
		}
	}
}

// HandleEvent is the hooks listener's OnEvent target. An event for an unknown terminal is ignored:
// a stray event racing a stop is expected.
func (t *Tracker) HandleEvent(ev harness.AgentEvent) {
	t.mu.Lock()
	recordID, ok := t.live[ev.TerminalID]
	if !ok {
		t.mu.Unlock()
		return
	}
	now := t.deps.Now()
	nowMs := now.UnixMilli()
	t.lastActive[recordID] = nowMs

	sessionChanged := false
	// The id lands in a later shell command line; only a plain token is trusted.
	if ev.Event == harness.EventSessionStart && harness.ValidSessionID(ev.SessionID) && t.agentSessionID[recordID] != ev.SessionID {
		t.agentSessionID[recordID] = ev.SessionID
		sessionChanged = true
	}
	flushNow := ev.Event == harness.EventTurnEnd || ev.Event == harness.EventSessionEnd
	backgroundChanged, markUnseen := t.trackStatusLocked(recordID, ev)
	t.mu.Unlock()

	if sessionChanged {
		if err := t.deps.Store.SetAgentSessionID(recordID, ev.SessionID); err != nil {
			slog.Warn("ade: handle event: set agent session id", "scope", "ade", "recordId", recordID, "err", err)
		}
	}
	if flushNow {
		if err := t.deps.Store.SetLastActive(recordID, nowMs); err != nil {
			slog.Warn("ade: handle event: set last active", "scope", "ade", "recordId", recordID, "err", err)
		}
	}
	if markUnseen {
		if err := t.deps.Store.SetUnseen(recordID, nowMs); err != nil {
			slog.Warn("ade: handle event: set unseen", "scope", "ade", "recordId", recordID, "err", err)
		}
	}
	if (sessionChanged || backgroundChanged || markUnseen) && t.deps.OnChange != nil {
		t.deps.OnChange()
	}
}

// trackStatusLocked updates the background count and wake flag for ev (mu held). backgroundChanged
// reports a count change; markUnseen is a main Stop that ended the work. Subagent events never arm a wake.
func (t *Tracker) trackStatusLocked(recordID string, ev harness.AgentEvent) (backgroundChanged, markUnseen bool) {
	switch ev.Event {
	case harness.EventToolStart:
		t.turn[recordID] = turnBusy
		t.tools[recordID] = t.tools[recordID].start(ev.ToolUseID)
		if ev.Wakes && ev.AgentID == "" {
			t.wake[recordID] = true
		}
	case harness.EventToolEnd:
		t.turn[recordID] = turnBusy
		if open, ok := t.tools[recordID]; ok {
			t.tools[recordID] = open.end(ev.ToolUseID)
		}
	case harness.EventPrompt:
		t.turn[recordID] = turnBusy
		if ev.AgentID == "" {
			delete(t.wake, recordID)
			delete(t.tools, recordID)
		}
	case harness.EventNotification:
		if ev.NeedsInput {
			t.turn[recordID] = turnInput
		}
	case harness.EventSessionEnd, harness.EventSessionStart:
		t.clearTurnLocked(recordID)
		if ev.AgentID == "" {
			delete(t.wake, recordID)
			backgroundChanged = t.setBackgroundLocked(recordID, 0)
		}
	case harness.EventSubagentEnd:
		backgroundChanged = t.setBackgroundLocked(recordID, ev.Background)
	case harness.EventTurnEnd:
		if ev.AgentID != "" {
			return false, false
		}
		armed := t.wake[recordID]
		delete(t.wake, recordID)
		delete(t.tools, recordID)
		backgroundChanged = t.setBackgroundLocked(recordID, ev.Background)
		markUnseen = ev.Background == 0 && !armed
		t.turn[recordID] = turnBusy
		if markUnseen {
			t.turn[recordID] = turnIdle
		}
	}
	return backgroundChanged, markUnseen
}

func (t *Tracker) setBackgroundLocked(recordID string, n int) bool {
	if t.background[recordID] == n {
		return false
	}
	if n == 0 {
		delete(t.background, recordID)
	} else {
		t.background[recordID] = n
	}
	return true
}

// Background is the live background task count of a running record, 0 when none or unknown.
func (t *Tracker) Background(recordID string) int {
	t.mu.Lock()
	defer t.mu.Unlock()
	return t.background[recordID]
}

// Send writes message to the live terminal of record sessionID as a bracketed paste plus Enter.
// The record id is the stable handle; the Claude session id changes on /clear.
func (t *Tracker) Send(sessionID, message string) error {
	t.mu.Lock()
	terminalID, ok := t.byRecord[sessionID]
	t.mu.Unlock()
	if !ok {
		return ErrSessionNotRunning
	}

	paste, enter := pasteBytes(message)
	if err := t.deps.WriteTerminal(terminalID, paste); err != nil {
		return fmt.Errorf("ade: send: %w", err)
	}
	if err := t.deps.WriteTerminal(terminalID, enter); err != nil {
		return fmt.Errorf("ade: send: %w", err)
	}
	return nil
}

// turnState is what the hook events say a live record is doing.
type turnState int

const (
	turnUnknown turnState = iota // no event yet, or a session just started
	turnBusy                     // a prompt or tool event came after the last Stop
	turnIdle                     // a main Stop with no background work and no wake armed
	turnInput                    // a permission or question prompt waits for the user
)

// openTools is a record's tool calls without an end event. A call with an id pairs by it, so a
// dropped end event for one call never hides the end of another; a call without one is only counted.
type openTools struct {
	ids  map[string]struct{}
	anon int
}

func (o openTools) count() int { return len(o.ids) + o.anon }

func (o openTools) start(id string) openTools {
	if id == "" {
		o.anon++
		return o
	}
	if o.ids == nil {
		o.ids = map[string]struct{}{}
	}
	o.ids[id] = struct{}{}
	return o
}

func (o openTools) end(id string) openTools {
	if id == "" {
		if o.anon > 0 {
			o.anon--
		}
		return o
	}
	delete(o.ids, id)
	return o
}

// TerminalOf returns the live terminal bound to recordID.
func (t *Tracker) TerminalOf(recordID string) (string, bool) {
	t.mu.Lock()
	defer t.mu.Unlock()
	id, ok := t.byRecord[recordID]
	return id, ok
}

// RecordOf returns the ade session record bound to a live terminal.
func (t *Tracker) RecordOf(terminalID string) (string, bool) {
	t.mu.Lock()
	defer t.mu.Unlock()
	id, ok := t.live[terminalID]
	return id, ok
}

// Get returns the recorded session, nil if none; it reads State and TerminalID only, which lastActive never touches.
func (t *Tracker) Get(id string) (*model.AdeSession, error) {
	return t.deps.Store.Get(id)
}

// MarkQuit flags live TUI records for the next start's restore offer. Call before terminals shut down;
// a failure only logs.
func (t *Tracker) MarkQuit() {
	t.mu.Lock()
	marks := make(map[string]bool, len(t.byRecord))
	for recordID := range t.byRecord {
		marks[recordID] = t.turn[recordID] == turnBusy || t.background[recordID] > 0 || t.tools[recordID].count() > 0
	}
	t.mu.Unlock()
	if err := t.deps.Store.MarkRestore(marks); err != nil {
		slog.Warn("ade: mark sessions for restore", "scope", "ade", "err", err)
	}
}

// Close flushes in-memory lastActive values to the store, after terminals closed and before the database closes.
func (t *Tracker) Close() error {
	t.mu.Lock()
	t.closed = true
	for _, timer := range t.graceTimers {
		timer.Stop()
	}
	t.graceTimers = map[string]*time.Timer{}
	t.mu.Unlock()
	t.graceWG.Wait()
	t.learnWG.Wait()

	t.mu.Lock()
	toFlush := make(map[string]int64, len(t.lastActive))
	for id, v := range t.lastActive {
		toFlush[id] = v
	}
	t.mu.Unlock()

	var errs []error
	for recordID, ms := range toFlush {
		if err := t.deps.Store.SetLastActive(recordID, ms); err != nil {
			errs = append(errs, fmt.Errorf("ade: close: flush %s: %w", recordID, err))
		}
	}
	return errors.Join(errs...)
}
