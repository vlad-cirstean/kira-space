// Package ade is the ADE engine: task board, run engine and session tracker.
// It never imports internal/bridge; bridge/adetask.go exposes it.
package ade

import (
	"context"
	"errors"
	"fmt"
	"hash/fnv"
	"log/slog"
	"os"
	"slices"
	"strings"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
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

// defaultGrace and defaultPendingTTL are NewTracker's zero-value defaults.
const (
	defaultGrace      = 30 * time.Second
	defaultPendingTTL = 2 * time.Minute
	// launchGuardWindow covers a double-click and the terminal mount round trip, not an abandoned
	// launch.
	launchGuardWindow = 10 * time.Second
)

// Sentinel errors from Prepare, Compose and Send; the bridge maps each to invalid-input.
var (
	ErrSessionNotFound   = errors.New("ade: session not found")
	ErrSessionWrongTask  = errors.New("ade: session belongs to another task")
	ErrSessionRunning    = errors.New("ade: session is already running")
	ErrSessionNotRunning = errors.New("ade: session is not running")
	ErrCommandMismatch   = errors.New("ade: composed command does not match the prepared command")
	// ErrResumeCwdNotDir: the resume's recorded cwd is a file.
	ErrResumeCwdNotDir = errors.New("ade: resume cwd exists and is not a directory")
)

type TrackerDeps struct {
	Store         *repos.AdeSessionsRepo
	LiveAgents    func() []terminal.AgentSession
	WriteTerminal func(terminalID string, data []byte) error
	Now           func() time.Time
	// OnChange fires when a persisted record's state changes; never under the lock.
	OnChange func()
	// OnStopped receives a record id after Reconcile marks it stopped; never under the lock.
	OnStopped func(recordID string)
	// OnCrashed receives a record id after Reconcile marks it stopped because its process ended
	// by itself with a non-zero exit code; never under the lock.
	OnCrashed func(recordID string, code int)
	// OnMail receives the mail a launch carried: composed once Compose recorded the launch, false
	// when the launch is aborted, so the messages queue again.
	OnMail func(taskID string, mailIDs []string, ref string, composed bool)
	// OnReceipt receives a main-session prompt, tool start or turn end, the events that can confirm
	// a paste. It runs before OnTurnEnd, never under the tracker's lock.
	OnReceipt func(recordID string, ev harness.AgentEvent)
	// OnDraft receives each change of a record's input line between empty and holding the owner's
	// unsent text; never under the tracker's lock.
	OnDraft func(recordID string, held bool)
	// OnAgentStarted receives a record id and shell pid once spawned; never under the lock.
	OnAgentStarted func(recordID string, pid int)
	// OnTurnEnd receives a record id when its main turn ends with no background work; never under
	// the lock.
	OnTurnEnd func(recordID string)
	// OnShell receives a main or sub session's shell tool start (done false) and end (done true)
	// with the hook's cwd, "" when it carried none; never under the lock.
	OnShell func(recordID, cwd string, done bool)
	// OnStop, OnCompact and OnBrief answer a main-session stop, a compacted start and a new or
	// cleared start with text for the agent, "" for none; never under the lock. Set through
	// SetAnswerHandlers.
	OnStop    func(recordID string) string
	OnCompact func(recordID string) string
	OnBrief   func(recordID string) string
	// OnReadRequest reports whether a session may read path without a prompt; never under the lock.
	// Set through SetAnswerHandlers.
	OnReadRequest func(recordID, path string) bool
	// OnFact receives each session fact (start, finished, input, compact, end); never under the
	// lock. Set through SetFactHandler.
	OnFact func(SessionFact)
	// Grace and PendingTTL default when zero; tests shorten Grace.
	Grace      time.Duration
	PendingTTL time.Duration
	Agent      harness.Selector
	// Ops and OpSubject, when set, record session stops.
	Ops       *oplog.Log
	OpSubject func(taskID string) string
	// AgentBin defaults to the provider's CLI name; a test seam beating the login-shell PATH.
	AgentBin string
	// ContextFile returns a launch's agent context path, "" or nil for none.
	ContextFile func() (string, error)
}

// pendingIntent is one Prepare call's record, keyed by terminalId and consumed once by Compose.
type pendingIntent struct {
	RecordID                  string
	AgentSessionID            string
	Cwd                       string
	Env                       []string // launch env; Compose returns it ahead of the hooks'
	Command                   string   // the base command Prepare returned; Compose refuses a mismatch
	Message                   string
	Resume                    bool
	CreatedAt                 time.Time
	TaskID, BranchID, Resumes string
	// Name is the spawned agent's name; Model and Effort are what it launched with.
	Name, Model, Effort string
	// Provider is the id of the provider that composed Command.
	Provider string
	// ConfigFile is the Kira-written provider config the listener extends in place; "" for none.
	ConfigFile string
	// AddDirs are extra dirs the hooks listener grants through its settings.
	AddDirs []string
	// Op is Prepare's session op; Compose ends it ok, an expired intent ends it failed.
	Op *oplog.Op
	// MailIDs are the mailbox messages folded into Message, MailRef the receipt ref they carry.
	MailIDs []string
	// Briefed: Message already holds what the start brief says.
	Briefed bool
	MailRef string
}

// PrepareArgs is Prepare's argument: TaskID required, BranchID "" means task level, Cwd an existing
// absolute directory.
type PrepareArgs struct {
	Cwd string
	// Resume is "" for a new session, else an ade_sessions.id to resume.
	Resume  string
	Message string
	// Provider is the launch's provider; empty means the active one; ignored with Resume.
	Provider string
	// Resumes is the agent session id a new record continues.
	TaskID, BranchID, Resumes string
	AddDirs                   []string
	MCPConfig                 string
	AllowedTools              []string
	// Op is the launch's op-log entry; nil records nothing.
	Op *oplog.Op
	// App is the app's agent settings for this launch; nil means none.
	App *harness.AppConfig
	// Hermetic and IsolationDir: hermetic mode and the Kira-owned dir a provider's Isolator
	// prepared.
	Hermetic     bool
	IsolationDir string
	// RecordID presets the new record's id when Resume is ""; "" mints one.
	RecordID string
	// Sandbox wraps the agent, Env adds launch env, DisallowedTools are denied; zero means
	// unconfined.
	Sandbox         *harness.SandboxExec
	Env             []string
	DisallowedTools []string
	// ContextFile is the caller's resolved agent context path; "" means look it up.
	ContextFile string
	// Name, Model and Effort describe a spawned agent: its name on the task, and the model and
	// effort it asked for ("" is the provider default).
	Name, Model, Effort string
	// MailIDs are the undelivered messages the caller folded into Message, MailRef their receipt
	// ref.
	MailIDs []string
	// Briefed: Message already holds what the start brief says, so the new session's start is not
	// answered with it; a later /clear is.
	Briefed bool
	// BriefFile is the brief written for a provider that reads it from a file; "" none.
	BriefFile string
	MailRef   string
}

// PrepareResult is Prepare's return: SessionID is the agent session id, stable across Compose but
// not /clear.
type PrepareResult struct {
	TerminalID string
	// RecordID is the ade_sessions row id (Send, FocusSession); SessionID is the agent session id.
	RecordID  string
	SessionID string
	Command   string
	Cwd       string
}

// Tracker tracks agent sessions; one instance is shared by the bound service, registry, hooks hub
// and task service.
type Tracker struct {
	deps TrackerDeps

	mu sync.Mutex
	// pending maps terminalId to the intent Prepare made; Compose consumes it, PendingTTL prunes
	// it.
	pending map[string]pendingIntent
	// live and byRecord are two directions of one relationship, kept in sync under mu.
	live     map[string]string // terminalId to recordId
	byRecord map[string]string // recordId to terminalId
	// spawnedAt is the grace clock: a racing Reconcile must not stop a new record.
	spawnedAt map[string]time.Time
	// lastActive flushes only on Stop, SessionEnd, grace stop and Close, not per tool call.
	lastActive map[string]int64
	// agentSessionID lets HandleEvent spot /clear without a DB read.
	agentSessionID map[string]string
	// background is the task count from the last Stop; wake marks an armed self-wake. Memory only.
	background map[string]int
	wake       map[string]bool
	// fresh marks records Compose inserted, so Abort deletes rather than stops them.
	fresh map[string]bool
	// mailed holds the mail a composed launch consumed, which Abort puts back.
	mailed map[string]mailedLaunch
	// drafts counts the owner's unsent input per record, memory only.
	drafts map[string]*draft
	// turn is each record's busy/idle state from hook events, memory only; missing means
	// turnUnknown.
	turn map[string]turnState
	// gated marks records whose last stop was blocked with a reminder: the next stop passes.
	gated map[string]bool
	// tools holds started, unended tool calls; MarkQuit counts an open call as work.
	tools map[string]openTools
	// toolAt is each record's last tool event time; memory only. Missing means no hook signal.
	toolAt map[string]time.Time
	// lastTool is each record's last started tool; memory, flushed at turn end, session end, stop.
	lastTool map[string]toolMark
	// compactSent marks records whose compact text was just answered: the next compact start
	// folds a reminder into its fact.
	compactSent map[string]bool
	// briefed marks records whose first message held the brief: their startup is not answered.
	briefed map[string]bool

	hooks func(provider, terminalID, cwd, command, configFile string, addDirs []string) (string, []string, error)
	// placer says which host serves a launch; nil keeps every launch local.
	placer func(terminalID, taskID string)

	// detaches reports whether a quit leaves a terminal's agent running; detached holds the records
	// MarkQuit left running, which Reconcile must not stop while their terminals close.
	detaches   func(terminalID string) bool
	detached   map[string]bool
	reattached []string
	// exits holds how a live terminal's process ended until Reconcile settles its record.
	exits map[string]agentExit

	// graceTimers are pending Reconcile timers, stopped by Close; graceWG waits for a running one.
	graceTimers map[string]*time.Timer
	graceWG     sync.WaitGroup
	closed      bool
	// learning marks records with a learnSessionID in flight; learnWG lets Close wait.
	learning map[string]bool
	learnWG  sync.WaitGroup
	// learnCwd stripes learnSessionID by cwd hash: one per cwd, stripe sharers wait.
	learnCwd [learnStripes]sync.Mutex
}

// toolMark is a record's last started tool; flushed is true once the store holds it.
type toolMark struct {
	name    string
	at      int64
	flushed bool
}

type mailedLaunch struct {
	taskID, ref string
	ids         []string
}

const learnStripes = 64

func (t *Tracker) learnLock(cwd string) *sync.Mutex {
	h := fnv.New32a()
	_, _ = h.Write([]byte(cwd))
	return &t.learnCwd[h.Sum32()%learnStripes]
}

// NewTracker applies TrackerDeps defaults.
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
		mailed:         map[string]mailedLaunch{},
		detached:       map[string]bool{},
		turn:           map[string]turnState{},
		drafts:         map[string]*draft{},
		tools:          map[string]openTools{},
		gated:          map[string]bool{},
		toolAt:         map[string]time.Time{},
		lastTool:       map[string]toolMark{},
		compactSent:    map[string]bool{},
		briefed:        map[string]bool{},
		graceTimers:    map[string]*time.Timer{},
		exits:          map[string]agentExit{},
		learning:       map[string]bool{},
	}
}

// SetTurnEndHandler installs TrackerDeps.OnTurnEnd after construction.
func (t *Tracker) SetTurnEndHandler(fn func(recordID string)) {
	t.mu.Lock()
	defer t.mu.Unlock()
	t.deps.OnTurnEnd = fn
}

// SetFactHandler installs TrackerDeps.OnFact after construction.
func (t *Tracker) SetFactHandler(fn func(SessionFact)) {
	t.mu.Lock()
	defer t.mu.Unlock()
	t.deps.OnFact = fn
}

func (t *Tracker) emitFact(f SessionFact) {
	t.mu.Lock()
	fn := t.deps.OnFact
	t.mu.Unlock()
	if fn != nil {
		fn(f)
	}
}

// SetShellHandler installs TrackerDeps.OnShell after construction.
func (t *Tracker) SetShellHandler(fn func(recordID, cwd string, done bool)) {
	t.mu.Lock()
	defer t.mu.Unlock()
	t.deps.OnShell = fn
}

// SetAnswerHandlers installs TrackerDeps.OnStop, OnCompact, OnBrief and OnReadRequest after
// construction.
func (t *Tracker) SetAnswerHandlers(onStop, onCompact, onBrief func(recordID string) string, onRead func(recordID, path string) bool) {
	t.mu.Lock()
	defer t.mu.Unlock()
	t.deps.OnStop, t.deps.OnCompact, t.deps.OnBrief, t.deps.OnReadRequest = onStop, onCompact, onBrief, onRead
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
	resumed := !t.fresh[recordID]
	t.mu.Unlock()
	if ok && fn != nil {
		fn(recordID, pid)
	}
	if ok {
		t.emitFact(SessionFact{Kind: FactStarted, RecordID: recordID, Resumed: resumed})
	}
}

type agentExit struct {
	code  int
	cause terminal.CloseCause
}

// OnAgentExit notes how a live agent terminal's process ended; Reconcile reads it when it stops
// the terminal's record.
func (t *Tracker) OnAgentExit(terminalID string, code int, cause terminal.CloseCause) {
	t.mu.Lock()
	defer t.mu.Unlock()
	if _, ok := t.live[terminalID]; ok {
		t.exits[terminalID] = agentExit{code: code, cause: cause}
	}
}

// SetCrashHandler installs TrackerDeps.OnCrashed after construction.
func (t *Tracker) SetCrashHandler(fn func(recordID string, code int)) {
	t.mu.Lock()
	defer t.mu.Unlock()
	t.deps.OnCrashed = fn
}

// SetMailHandler installs TrackerDeps.OnMail after construction.
func (t *Tracker) SetMailHandler(fn func(taskID string, mailIDs []string, ref string, composed bool)) {
	t.mu.Lock()
	defer t.mu.Unlock()
	t.deps.OnMail = fn
}

// SetStoppedHandler installs TrackerDeps.OnStopped; call before any window exists, as the engine is
// built after the tracker.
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

// PendingTaskOf is the task a prepared launch of terminalID belongs to; "" for none.
func (t *Tracker) PendingTaskOf(terminalID string) string {
	t.mu.Lock()
	defer t.mu.Unlock()
	return t.pending[terminalID].TaskID
}

// SetPlacer installs the callback that tells the runner fleet which host serves a task's launch;
// call once before any window exists.
func (t *Tracker) SetPlacer(fn func(terminalID, taskID string)) {
	t.mu.Lock()
	defer t.mu.Unlock()
	t.placer = fn
}

func (t *Tracker) placerFn() func(terminalID, taskID string) {
	t.mu.Lock()
	defer t.mu.Unlock()
	return t.placer
}

func (t *Tracker) hooksFn() func(string, string, string, string, string, []string) (string, []string, error) {
	t.mu.Lock()
	defer t.mu.Unlock()
	return t.hooks
}

// pruneExpiredPendingLocked drops intents older than PendingTTL (mu held), returning record ids.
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

// releaseExpired tells OnStopped about intents that never composed; mu must not be held.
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
		ContextFile: contextFile, BriefFile: args.BriefFile, App: args.App,
		Hermetic: args.Hermetic, IsolationDir: args.IsolationDir,
		Sandbox: args.Sandbox, DisallowedTools: args.DisallowedTools, Model: args.Model, Effort: args.Effort,
	})
	launch.Env = append(launch.Env, args.Env...)
	command, agentSessionID := launch.Command, launch.SessionID

	terminalID := ids.NewID()
	intent := pendingIntent{
		RecordID: recordID, AgentSessionID: agentSessionID, Env: launch.Env, ConfigFile: launch.ConfigFile, AddDirs: launch.AddDirs, Cwd: cwd, Command: command, Message: args.Message,
		Resume: args.Resume != "", CreatedAt: now,
		TaskID: args.TaskID, BranchID: args.BranchID, Resumes: args.Resumes, Name: args.Name, Model: args.Model, Effort: args.Effort,
		Provider: agent.ID(), Op: args.Op, MailIDs: args.MailIDs, Briefed: args.Briefed, MailRef: args.MailRef,
	}

	var superseded []*oplog.Op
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
				superseded = append(superseded, p.Op)
			}
		}
	}
	t.pending[terminalID] = intent
	t.mu.Unlock()
	for _, op := range superseded {
		op.Finish(oplog.StatusError, opLaunchSuperseded)
	}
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
	// Resume uses the recorded cwd, never args.Cwd: a session must not resume where it never ran.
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

func errSessionIDUnknown() error {
	return invalid("%s", i18n.T("backend.space.ade.sessionIdUnknown.body", nil))
}

const locateTimeout = 10 * time.Second

// learnSessionID returns recordID's stored agent session id.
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
	// One learner per cwd: two records could both pick the same candidate before either stored.
	mu := t.learnLock(rec.Cwd)
	mu.Lock()
	defer mu.Unlock()
	ctx, cancel := context.WithTimeout(context.Background(), locateTimeout)
	defer cancel()
	// A failed lookup counts as taken: claiming another record's conversation is worse than none.
	taken := func(id string) bool {
		owned, err := t.deps.Store.AgentSessionIDOwnedExcept(id, recordID)
		if err != nil {
			slog.Warn("ade: check agent session owner", "scope", "ade", "recordId", recordID, "err", err)
			return true
		}
		return owned
	}
	id, err := loc.FindSession(ctx, harness.SessionQuery{Cwd: rec.Cwd, Since: time.UnixMilli(rec.StartedAt), Taken: taken})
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

// learnAsync runs learnSessionID in the background; FindSession takes seconds, so Stop never waits.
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

// expirePending releases a never-composed intent after PendingTTL so its grant is not held.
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

// hasPending reports whether a matching launch awaits Compose within launchGuardWindow.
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

// Compose is BoundService.ComposeAgent's target for every agent launch; no intent for terminalID
// means hooks-only composition, no record.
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
			// Intent is consumed and no live entry exists: nothing else releases the launch's
			// grant, config files, isolation dir and sandbox. A raced resume keeps its binding,
			// which the winning session's stop releases.
			if !errors.Is(composeErr, ErrSessionRunning) {
				t.releaseExpired([]string{intent.RecordID})
			}
			return
		}
		intent.Op.Finish(oplog.StatusOK, "")
	}()
	if command != intent.Command {
		return "", nil, ErrCommandMismatch
	}

	// Build the command first: Open rejects an over-long one afterwards, leaving a row for a run
	// that never was.
	composed, env, err := t.applyLaunchHooks(intent, terminalID, cwd, command)
	if err != nil {
		return "", nil, err
	}
	now := t.deps.Now()
	if err := t.recordLaunch(intent, terminalID, now); err != nil {
		return "", nil, err
	}
	t.registerLive(intent, terminalID, now)
	if len(intent.MailIDs) > 0 {
		t.mu.Lock()
		t.mailed[intent.RecordID] = mailedLaunch{taskID: intent.TaskID, ids: intent.MailIDs, ref: intent.MailRef}
		onMail := t.deps.OnMail
		t.mu.Unlock()
		if onMail != nil {
			onMail(intent.TaskID, intent.MailIDs, intent.MailRef, true)
		}
	}

	// Compose runs before the PTY registers, so a racing Reconcile must not stop a new record.

	if t.deps.OnChange != nil {
		t.deps.OnChange()
	}

	return composed, env, nil
}

// applyLaunchHooks applies hooks and the prompt to the launch command and returns it with the env.
func (t *Tracker) applyLaunchHooks(intent pendingIntent, terminalID, cwd, command string) (string, []string, error) {
	composed, env := command, slices.Clone(intent.Env)
	if place := t.placerFn(); place != nil && intent.TaskID != "" {
		place(terminalID, intent.TaskID)
	}
	if hooks := t.hooksFn(); hooks != nil {
		var hookEnv []string
		var err error
		if composed, hookEnv, err = hooks(intent.Provider, terminalID, cwd, command, intent.ConfigFile, intent.AddDirs); err != nil {
			return "", nil, err
		}
		env = append(env, hookEnv...)
	}
	if intent.Message != "" {
		// A trailing variadic flag (--disallowedTools a b) would swallow the prompt.
		agent, err := t.deps.Agent.For(intent.Provider)
		if err != nil {
			return "", nil, err
		}
		composed = agent.WithPrompt(composed, normalizeMessage(intent.Message))
	}
	if len(composed) > terminal.MaxCommandBytes {
		return "", nil, fmt.Errorf("%w: command is too long", ErrInvalidInput)
	}
	return composed, env, nil
}

// recordLaunch marks a resumed record running or inserts a fresh one.
func (t *Tracker) recordLaunch(intent pendingIntent, terminalID string, now time.Time) error {
	if intent.Resume {
		// Reserve before MarkRunning so concurrent composes cannot resume one record.
		t.mu.Lock()
		if _, held := t.byRecord[intent.RecordID]; held {
			t.mu.Unlock()
			return ErrSessionRunning
		}
		t.byRecord[intent.RecordID] = terminalID
		t.mu.Unlock()
		if err := t.deps.Store.MarkRunning(intent.RecordID, terminalID, now.UnixMilli()); err != nil {
			t.mu.Lock()
			delete(t.byRecord, intent.RecordID)
			t.mu.Unlock()
			return fmt.Errorf("ade: compose: %w", err)
		}
		return nil
	}
	rec := model.AdeSession{
		ID: intent.RecordID, AgentSessionID: intent.AgentSessionID, Cwd: intent.Cwd,
		State: model.AdeSessionStateRunning, TerminalID: terminalID,
		StartedAt: now.UnixMilli(), LastActiveAt: now.UnixMilli(),
		Mode: model.AdeSessionModeTUI, TaskID: intent.TaskID, BranchID: intent.BranchID,
		Resumes: intent.Resumes, Provider: intent.Provider, Name: intent.Name, Model: intent.Model, Effort: intent.Effort,
	}
	if err := t.deps.Store.InsertTUI(rec); err != nil {
		return fmt.Errorf("ade: compose: %w", err)
	}
	return nil
}

// registerLive tracks the launched record under its terminal.
func (t *Tracker) registerLive(intent pendingIntent, terminalID string, now time.Time) {
	t.mu.Lock()
	defer t.mu.Unlock()
	t.live[terminalID] = intent.RecordID
	t.byRecord[intent.RecordID] = terminalID
	t.spawnedAt[intent.RecordID] = now
	t.agentSessionID[intent.RecordID] = intent.AgentSessionID
	if !intent.Resume {
		t.fresh[intent.RecordID] = true
	}
	if intent.Briefed {
		t.briefed[intent.RecordID] = true
	} else {
		delete(t.briefed, intent.RecordID)
	}
	t.armGraceLocked(intent.RecordID)
}

// Abort is BoundService.AbortAgent's target after Open failed: a fresh record is deleted, a resumed
// one returns to stopped.
func (t *Tracker) Abort(terminalID string) {
	t.mu.Lock()
	recordID, ok := t.live[terminalID]
	if !ok {
		t.mu.Unlock()
		return
	}
	fresh := t.fresh[recordID]
	mail, mailed := t.mailed[recordID]
	delete(t.mailed, recordID)
	delete(t.live, terminalID)
	delete(t.exits, terminalID)
	delete(t.byRecord, recordID)
	delete(t.spawnedAt, recordID)
	delete(t.lastActive, recordID)
	delete(t.lastTool, recordID)
	delete(t.compactSent, recordID)
	delete(t.briefed, recordID)
	delete(t.agentSessionID, recordID)
	delete(t.background, recordID)
	delete(t.wake, recordID)
	delete(t.fresh, recordID)
	delete(t.drafts, recordID)
	t.clearTurnLocked(recordID)
	if timer := t.graceTimers[recordID]; timer != nil {
		timer.Stop()
		delete(t.graceTimers, recordID)
	}
	now := t.deps.Now().UnixMilli()
	t.mu.Unlock()
	t.recordSessionEnd(recordID, oplog.TriggerAuto, oplog.StatusError, opTerminalLost)
	if mailed {
		t.mu.Lock()
		onMail := t.deps.OnMail
		t.mu.Unlock()
		if onMail != nil {
			onMail(mail.taskID, mail.ids, mail.ref, false)
		}
	}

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
	// Release per-session state (Take over binding, MCP config, token) even when the write fails.
	t.mu.Lock()
	onStopped := t.deps.OnStopped
	t.mu.Unlock()
	if onStopped != nil {
		onStopped(recordID)
	}
}

// armGraceLocked schedules the Reconcile after a record's grace window; mu is held.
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

func (t *Tracker) clearTurnLocked(recordID string) {
	delete(t.turn, recordID)
	delete(t.tools, recordID)
}

// forgetLocked drops a live record's in-memory state and returns its activity clock; ok is false
// when untracked.
func (t *Tracker) forgetLocked(recordID string, now time.Time) (lastActive int64, ok bool) {
	terminalID, ok := t.byRecord[recordID]
	if !ok {
		return 0, false
	}
	delete(t.byRecord, recordID)
	delete(t.live, terminalID)
	delete(t.exits, terminalID)
	delete(t.spawnedAt, recordID)
	lastActive, kept := t.lastActive[recordID]
	if kept {
		delete(t.lastActive, recordID)
	} else {
		lastActive = now.UnixMilli()
	}
	delete(t.agentSessionID, recordID)
	delete(t.toolAt, recordID)
	delete(t.lastTool, recordID)
	delete(t.compactSent, recordID)
	delete(t.briefed, recordID)
	delete(t.gated, recordID)
	delete(t.fresh, recordID)
	delete(t.mailed, recordID)
	delete(t.drafts, recordID)
	t.clearTurnLocked(recordID)
	delete(t.wake, recordID)
	delete(t.background, recordID)
	if timer := t.graceTimers[recordID]; timer != nil {
		timer.Stop()
		delete(t.graceTimers, recordID)
	}
	return lastActive, true
}

// Stop ends a live record now, skipping grace, for a deliberate terminal close (Restart).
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
	// Mark before forgetting: a failed write leaves the terminal tracked, so a retry works.
	if err := t.deps.Store.MarkStopped(recordID, lastActive); err != nil {
		return fmt.Errorf("ade: stop: mark stopped: %w", err)
	}
	t.mu.Lock()
	mark := t.lastTool[recordID]
	t.forgetLocked(recordID, t.deps.Now())
	t.mu.Unlock()
	t.flushTool(recordID, mark)
	t.learnAsync(recordID)
	t.recordSessionEnd(recordID, oplog.TriggerUser, oplog.StatusOK, "")
	if t.deps.OnChange != nil {
		t.deps.OnChange()
	}
	t.emitFact(SessionFact{Kind: FactEnded, RecordID: recordID, Tool: mark.name, Ended: adewire.SessionClosed})
	t.mu.Lock()
	onStopped := t.deps.OnStopped
	t.mu.Unlock()
	if onStopped != nil {
		onStopped(recordID)
	}
	return nil
}

// Reconcile stops tracked records whose terminal is gone and grace elapsed; idempotent.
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
		if !ok || t.detached[recordID] {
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
	crashed := map[string]int{}
	marks := make(map[string]toolMark, len(toStop))
	for _, recordID := range toStop {
		marks[recordID] = t.lastTool[recordID]
		terminalID := t.byRecord[recordID]
		if x, ok := t.exits[terminalID]; ok && x.cause == terminal.CauseNone && x.code != 0 {
			crashed[recordID] = x.code
		}
		delete(t.exits, terminalID)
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
		t.flushTool(recordID, marks[recordID])
	}
	t.learnAsync(stopped...)
	for _, recordID := range stopped {
		t.recordSessionEnd(recordID, oplog.TriggerAuto, oplog.StatusOK, "")
	}
	if len(stopped) > 0 && t.deps.OnChange != nil {
		t.deps.OnChange()
	}
	t.mu.Lock()
	onStopped, onCrashed := t.deps.OnStopped, t.deps.OnCrashed
	t.mu.Unlock()
	for _, recordID := range stopped {
		f := SessionFact{Kind: FactEnded, RecordID: recordID, Tool: marks[recordID].name, Ended: adewire.SessionExited}
		if code, ok := crashed[recordID]; ok {
			f.Ended, f.Code = adewire.SessionCrashed, code
		}
		t.emitFact(f)
		if onStopped != nil {
			onStopped(recordID)
		}
		if code, ok := crashed[recordID]; ok && onCrashed != nil {
			onCrashed(recordID, code)
		}
	}
}

// Answer is the hooks listener's Answer target for an Answerable event: text goes back to the
// agent.
// A stop that follows a blocked one passes, so the agent is stopped at most once per reminder; the
// handlers run outside the lock.
func (t *Tracker) Answer(ev harness.AgentEvent) string {
	t.mu.Lock()
	recordID, ok := t.live[ev.TerminalID]
	onStop, onCompact, onBrief, onRead := t.deps.OnStop, t.deps.OnCompact, t.deps.OnBrief, t.deps.OnReadRequest
	// The first message already carried the brief; a /clear drops it, so only startup is skipped.
	briefed := ok && ev.Event == harness.EventSessionStart && ev.Source == "startup" && t.briefed[recordID]
	if briefed {
		delete(t.briefed, recordID)
	}
	passing := false
	if ok && ev.Event == harness.EventTurnEnd && t.gated[recordID] {
		delete(t.gated, recordID)
		passing = true
	}
	t.mu.Unlock()
	if !ok {
		return ""
	}
	var text string
	switch {
	case ev.Event == harness.EventReadRequest:
		// The codec encodes the allow itself; any text means allow.
		if onRead != nil && onRead(recordID, ev.ReadPath) {
			text = "allow"
		}
	case ev.Event == harness.EventSessionStart && ev.Source != "compact":
		if !briefed && onBrief != nil {
			text = onBrief(recordID)
		}
	case ev.Event == harness.EventSessionStart && onCompact != nil:
		text = onCompact(recordID)
		if text != "" {
			t.mu.Lock()
			if _, live := t.byRecord[recordID]; live {
				t.compactSent[recordID] = true
			}
			t.mu.Unlock()
		}
	case ev.Event == harness.EventTurnEnd && onStop != nil:
		// A passing stop still reaches the board, which forwards a finished step then.
		text = onStop(recordID)
		if passing {
			text = ""
		}
		if text != "" {
			t.mu.Lock()
			if _, live := t.byRecord[recordID]; live {
				t.gated[recordID] = true
			}
			t.mu.Unlock()
		}
	}
	return text
}

// HandleEvent is the hooks listener's OnEvent target; events for unknown terminals are ignored.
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
	backgroundChanged, markUnseen, fact := t.trackStatusLocked(recordID, ev)
	out := t.sessionFactLocked(recordID, fact)
	var toolFlush toolMark
	if flushNow {
		toolFlush = t.takeUnflushedToolLocked(recordID)
	}
	// A resumed session sits idle at its prompt: mail queued while it was down is due now. A
	// compaction also starts a session, mid-turn.
	resumedIdle := ev.Event == harness.EventSessionStart && ev.AgentID == "" && ev.Source != "compact" && !t.fresh[recordID]
	if resumedIdle {
		t.turn[recordID] = turnIdle
	}
	onTurnEnd := t.deps.OnTurnEnd
	onShell := t.deps.OnShell
	onReceipt, onDraft := t.deps.OnReceipt, t.deps.OnDraft
	released := t.clearDraftLocked(recordID, ev)
	t.mu.Unlock()

	w := eventWrites{sessionChanged: sessionChanged, flushNow: flushNow, markUnseen: markUnseen, toolFlush: toolFlush}
	if ev.Event == harness.EventTurnEnd && ev.AgentID == "" {
		w.lastMessage = strings.TrimSpace(ev.LastAssistantMessage)
	}
	t.persistEvent(recordID, ev, nowMs, w)
	if (sessionChanged || backgroundChanged || markUnseen || w.lastMessage != "") && t.deps.OnChange != nil {
		t.deps.OnChange()
	}
	if onReceipt != nil && ev.AgentID == "" && (ev.Event == harness.EventPrompt || ev.Event == harness.EventToolStart || ev.Event == harness.EventTurnEnd) {
		onReceipt(recordID, ev)
	}
	if released && onDraft != nil {
		onDraft(recordID, false)
	}
	if (markUnseen || resumedIdle) && onTurnEnd != nil {
		onTurnEnd(recordID)
	}
	if fact != "" {
		t.emitFact(out)
	}
	notifyShell(onShell, recordID, ev)
}

// sessionFactLocked is the fact an event raised (mu held); the zero fact when none.
func (t *Tracker) sessionFactLocked(recordID string, fact SessionFactKind) SessionFact {
	if fact == "" {
		return SessionFact{}
	}
	out := SessionFact{Kind: fact, RecordID: recordID}
	switch fact {
	case FactFinished:
		out.Tool = t.lastTool[recordID].name
	case FactCompact:
		if t.compactSent[recordID] {
			out.Reminder = adewire.ReminderCompact
			delete(t.compactSent, recordID)
		}
	}
	return out
}

// takeUnflushedToolLocked marks the last tool flushed and returns it; zero when none is due (mu
// held).
func (t *Tracker) takeUnflushedToolLocked(recordID string) toolMark {
	m := t.lastTool[recordID]
	if m.name == "" || m.flushed {
		return toolMark{}
	}
	m.flushed = true
	t.lastTool[recordID] = m
	return m
}

// eventWrites are the store writes one event calls for.
type eventWrites struct {
	sessionChanged, flushNow, markUnseen bool
	toolFlush                            toolMark
	// lastMessage is the trimmed main Stop text to store, "" keeps the previous one.
	lastMessage string
}

// persistEvent applies the store writes of an event; a failed write only logs.
func (t *Tracker) persistEvent(recordID string, ev harness.AgentEvent, nowMs int64, w eventWrites) {
	if w.sessionChanged {
		if err := t.deps.Store.SetAgentSessionID(recordID, ev.SessionID); err != nil {
			slog.Warn("ade: handle event: set agent session id", "scope", "ade", "recordId", recordID, "err", err)
		}
	}
	if w.flushNow {
		if err := t.deps.Store.SetLastActive(recordID, nowMs); err != nil {
			slog.Warn("ade: handle event: set last active", "scope", "ade", "recordId", recordID, "err", err)
		}
	}
	if w.toolFlush.name != "" {
		if err := t.deps.Store.SetLastTool(recordID, w.toolFlush.name, w.toolFlush.at); err != nil {
			slog.Warn("ade: handle event: set last tool", "scope", "ade", "recordId", recordID, "err", err)
		}
	}
	if w.lastMessage != "" {
		if err := t.deps.Store.SetLastMessage(recordID, w.lastMessage, nowMs); err != nil {
			slog.Warn("ade: handle event: set last message", "scope", "ade", "recordId", recordID, "err", err)
		}
	}
	if w.markUnseen {
		if err := t.deps.Store.SetUnseen(recordID, nowMs); err != nil {
			slog.Warn("ade: handle event: set unseen", "scope", "ade", "recordId", recordID, "err", err)
		}
	}
}

// notifyShell tells onShell about a shell tool starting or ending.
func notifyShell(onShell func(recordID, cwd string, done bool), recordID string, ev harness.AgentEvent) {
	if onShell == nil || !harness.IsShellTool(ev.ToolName) {
		return
	}
	switch ev.Event {
	case harness.EventToolStart:
		onShell(recordID, ev.Cwd, false)
	case harness.EventToolEnd:
		onShell(recordID, ev.Cwd, true)
	}
}

// trackStatusLocked updates the background count and wake flag (mu held); subagent events never arm
// a wake.
func (t *Tracker) trackStatusLocked(recordID string, ev harness.AgentEvent) (backgroundChanged, markUnseen bool, fact SessionFactKind) {
	switch ev.Event {
	case harness.EventToolStart:
		t.turn[recordID] = turnBusy
		t.tools[recordID] = t.tools[recordID].start(ev.ToolUseID)
		t.toolAt[recordID] = t.deps.Now()
		if ev.ToolName != "" {
			t.lastTool[recordID] = toolMark{name: ev.ToolName, at: t.deps.Now().UnixMilli()}
		}
		if ev.Wakes && ev.AgentID == "" {
			t.wake[recordID] = true
		}
	case harness.EventToolEnd:
		t.turn[recordID] = turnBusy
		if open, ok := t.tools[recordID]; ok {
			t.tools[recordID] = open.end(ev.ToolUseID)
		}
		t.toolAt[recordID] = t.deps.Now()
	case harness.EventPrompt:
		t.turn[recordID] = turnBusy
		if ev.AgentID == "" {
			delete(t.wake, recordID)
			delete(t.tools, recordID)
		}
	case harness.EventNotification:
		if ev.NeedsInput {
			if t.turn[recordID] != turnInput && ev.AgentID == "" {
				fact = FactInput
			}
			t.turn[recordID] = turnInput
		}
	case harness.EventSessionEnd, harness.EventSessionStart:
		if ev.Event == harness.EventSessionStart && ev.Source == "compact" {
			if ev.AgentID == "" {
				fact = FactCompact
			}
			return false, false, fact // the session goes on: turn, wake and background tasks stay
		}
		t.clearTurnLocked(recordID)
		if ev.AgentID == "" {
			delete(t.wake, recordID)
			backgroundChanged = t.setBackgroundLocked(recordID, 0)
		}
	case harness.EventSubagentEnd:
		backgroundChanged = t.setBackgroundLocked(recordID, ev.Background)
	case harness.EventTurnEnd:
		if ev.AgentID != "" {
			return false, false, ""
		}
		armed := t.wake[recordID]
		delete(t.wake, recordID)
		delete(t.tools, recordID)
		backgroundChanged = t.setBackgroundLocked(recordID, ev.Background)
		markUnseen = ev.Background == 0 && !armed
		t.turn[recordID] = turnBusy
		if markUnseen {
			t.turn[recordID] = turnIdle
			fact = FactFinished
		}
	}
	return backgroundChanged, markUnseen, fact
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

// flushTool stores a record's unflushed last tool when it is stopped.
func (t *Tracker) flushTool(recordID string, m toolMark) {
	if m.name == "" || m.flushed {
		return
	}
	if err := t.deps.Store.SetLastTool(recordID, m.name, m.at); err != nil {
		slog.Warn("ade: set last tool", "scope", "ade", "recordId", recordID, "err", err)
	}
}

// LastTool is a running record's live last tool name and ms time, "" and 0 when none.
func (t *Tracker) LastTool(recordID string) (string, int64) {
	t.mu.Lock()
	defer t.mu.Unlock()
	m := t.lastTool[recordID]
	return m.name, m.at
}

// Background is a running record's live background task count, 0 when none or unknown.
func (t *Tracker) Background(recordID string) int {
	t.mu.Lock()
	defer t.mu.Unlock()
	return t.background[recordID]
}

// Idle reports a live record whose last turn ended with no background work.
func (t *Tracker) Idle(recordID string) bool {
	t.mu.Lock()
	defer t.mu.Unlock()
	_, live := t.byRecord[recordID]
	return live && t.turn[recordID] == turnIdle
}

// clearDraftLocked drops the draft once the agent took a prompt or started over; it reports that
// unsent text was there. A compaction leaves the input line alone.
func (t *Tracker) clearDraftLocked(recordID string, ev harness.AgentEvent) bool {
	if ev.AgentID != "" || (ev.Event != harness.EventPrompt && (ev.Event != harness.EventSessionStart || ev.Source == "compact")) {
		return false
	}
	d := t.drafts[recordID]
	delete(t.drafts, recordID)
	return d != nil && !d.empty()
}

// NoteInput feeds one write of the owner's input to the terminal's draft count. Input to a waiting
// permission or question prompt is no draft.
func (t *Tracker) NoteInput(terminalID string, data []byte) {
	t.mu.Lock()
	recordID, ok := t.live[terminalID]
	if !ok || t.turn[recordID] == turnInput {
		t.mu.Unlock()
		return
	}
	d := t.drafts[recordID]
	if d == nil {
		d = &draft{}
		t.drafts[recordID] = d
	}
	was := !d.empty()
	d.feed(data)
	held, onDraft := !d.empty(), t.deps.OnDraft
	t.mu.Unlock()
	if held != was && onDraft != nil {
		onDraft(recordID, held)
	}
}

// DraftHeld reports unsent text on a record's input line.
func (t *Tracker) DraftHeld(recordID string) bool {
	t.mu.Lock()
	defer t.mu.Unlock()
	d := t.drafts[recordID]
	return d != nil && !d.empty()
}

// TurnState names a record's turn for agent.read: working, idle, needs input, stopped or unknown.
func (t *Tracker) TurnState(recordID string) string {
	t.mu.Lock()
	defer t.mu.Unlock()
	if _, live := t.byRecord[recordID]; !live {
		return "stopped"
	}
	switch t.turn[recordID] {
	case turnBusy:
		return "working"
	case turnIdle:
		return "idle"
	case turnInput:
		return "needs input"
	}
	return "unknown"
}

// ToolAt is when a record's last tool event fired, zero without one.
func (t *Tracker) ToolAt(recordID string) time.Time {
	t.mu.Lock()
	defer t.mu.Unlock()
	return t.toolAt[recordID]
}

// SetReceiptHandlers installs TrackerDeps.OnReceipt and OnDraft after construction.
func (t *Tracker) SetReceiptHandlers(receipt func(string, harness.AgentEvent), draft func(string, bool)) {
	t.mu.Lock()
	defer t.mu.Unlock()
	t.deps.OnReceipt, t.deps.OnDraft = receipt, draft
}

// Send pastes message into a record's live terminal plus Enter; the record id is stable across
// /clear.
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

type turnState int

const (
	turnUnknown turnState = iota // no event yet, or a session just started
	turnBusy                     // a prompt or tool event after the last Stop
	turnIdle                     // a main Stop with no background work or wake
	turnInput                    // a permission or question prompt waits
)

// ToolWindow reports whether the agent session ran a tool call now or within grace. known is false
// with no tool event seen for it (no hook signal), so the caller cannot tell.
func (t *Tracker) ToolWindow(sessionID string, grace time.Duration) (known, active bool) {
	t.mu.Lock()
	defer t.mu.Unlock()
	for rec, at := range t.toolAt {
		if rec != sessionID && t.agentSessionID[rec] != sessionID {
			continue
		}
		known = true
		if t.tools[rec].count() > 0 || t.deps.Now().Sub(at) <= grace {
			return true, true
		}
	}
	return known, false
}

// openTools holds tool calls without an end event; id-less calls are only counted.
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

// Get returns the recorded session, nil if none; it reads State and TerminalID only, never
// lastActive.
func (t *Tracker) Get(id string) (*model.AdeSession, error) {
	return t.deps.Store.Get(id)
}

// SetDetaches installs the check MarkQuit uses to leave a record running: its agent survives the
// quit on the runner and the next start reattaches it.
func (t *Tracker) SetDetaches(fn func(terminalID string) bool) {
	t.mu.Lock()
	t.detaches = fn
	t.mu.Unlock()
}

// ReattachAll adopts every running TUI record whose agent outlived the last process: attach
// reports whether the terminal is live again. Adopted records count as running from now, so the
// restore offer and boot recovery leave them alone. It returns their ids.
func (t *Tracker) ReattachAll(attach func(rec model.AdeSession) bool) []string {
	rows, err := t.deps.Store.ListRunningTUI()
	if err != nil {
		slog.Warn("ade: reattach: list running", "scope", "ade", "err", err)
		return nil
	}
	var ids []string
	for _, rec := range rows {
		if rec.TerminalID == "" {
			continue
		}
		// Tracked before the attach: the journal replays hook events as soon as it opens.
		now := t.deps.Now()
		t.mu.Lock()
		t.live[rec.TerminalID] = rec.ID
		t.byRecord[rec.ID] = rec.TerminalID
		t.spawnedAt[rec.ID] = now
		t.agentSessionID[rec.ID] = rec.AgentSessionID
		t.armGraceLocked(rec.ID)
		t.mu.Unlock()
		if attach(rec) {
			ids = append(ids, rec.ID)
			continue
		}
		t.mu.Lock()
		t.forgetLocked(rec.ID, now)
		t.mu.Unlock()
	}
	t.mu.Lock()
	t.reattached = ids
	t.mu.Unlock()
	return ids
}

// Reattached lists the record ids ReattachAll adopted.
func (t *Tracker) Reattached() []string {
	t.mu.Lock()
	defer t.mu.Unlock()
	return slices.Clone(t.reattached)
}

// MarkQuit flags live TUI records for the next start's restore offer; call before terminals shut
// down. A record whose agent detaches stays running and unflagged.
func (t *Tracker) MarkQuit() {
	t.mu.Lock()
	detaches := t.detaches
	marks := make(map[string]bool, len(t.byRecord))
	terminals := make(map[string]string, len(t.byRecord))
	for recordID, terminalID := range t.byRecord {
		marks[recordID] = t.turn[recordID] == turnBusy || t.background[recordID] > 0 || t.tools[recordID].count() > 0
		terminals[recordID] = terminalID
	}
	t.mu.Unlock()
	if detaches != nil {
		// Outside mu: the check reads the tracker back.
		for recordID, terminalID := range terminals {
			if detaches(terminalID) {
				delete(marks, recordID)
				t.setDetached(recordID)
			}
		}
	}
	if err := t.deps.Store.MarkRestore(marks); err != nil {
		slog.Warn("ade: mark sessions for restore", "scope", "ade", "err", err)
	}
}

func (t *Tracker) setDetached(recordID string) {
	t.mu.Lock()
	defer t.mu.Unlock()
	t.detached[recordID] = true
}

// Close flushes lastActive values to the store, after terminals closed and before the database
// closes.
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
