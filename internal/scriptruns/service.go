package scriptruns

import (
	"context"
	"database/sql"
	"errors"
	"fmt"
	"log/slog"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/internal/agentcfg"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/agentsandbox"
	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/llmprompts"
	"github.com/kirathecat/kira-studio/internal/prompts"
	"github.com/kirathecat/kira-studio/internal/runoutcome"
	"github.com/kirathecat/kira-studio/internal/scripts"
	"github.com/kirathecat/kira-studio/internal/secrets"
	"github.com/kirathecat/kira-studio/internal/terminal"
	"github.com/kirathecat/kira-studio/internal/termtext"
	"github.com/kirathecat/kira-studio/internal/tokenauth"
)

const (
	termTailBytes = 64 << 10
	termTailLines = 40
)

// Service owns the run lifecycle; it is the terminal.ScriptLauncher.
type Service struct {
	Runs     *Repo
	Scripts  *scripts.Repo
	Registry *terminal.Registry
	// ADE is Kira Space's task board; nil in Studio.
	ADE ADE
	// Home is the app data folder; App is "Studio" or "Space", named in reasons.
	Home string
	App  string
	Emit func(Run)
	Now  func() time.Time

	EmitLog     func(LogPush)
	Agent       harness.Selector
	ContextFile func() (string, error)
	AgentConfig agentcfg.PrepareFunc
	// Environment reads a run's environment binding; nil means runs read none.
	Environment scripts.EnvSource
	// Servers is where a smart run's ticked MCP servers come from (hermetic: app settings, else the
	// CLI's list); zero reads the CLI.
	Servers agentcfg.ServerSource
	// Hermetic reports the agent.hermetic setting, read fresh per launch; nil = on.
	Hermetic     func() bool
	Getenv       func(string) string
	SmartTimeout time.Duration
	// Prompts routes a waiting run's confirm popup to a window and OS notification; nil routes
	// none.
	Prompts prompts.Sink
	// LlmPrompts resolves the report suffixes and server texts; nil means the registry defaults.
	LlmPrompts llmprompts.Source
	// Sandbox confines smart runs in dir mode worktrees; nil means none, as in Studio.
	Sandbox         agentsandbox.Enforcer
	ScheduleTimeout time.Duration
	// Runner is the local kira-runner background scripts run on, so they outlive an app update; nil
	// runs them in this process. Masks seals each such run's secret values, GrantStore keeps the
	// smart runs' MCP grants; a nil Masks keeps runs in process too.
	Runner     RunnerHost
	Masks      *secrets.Store
	GrantStore tokenauth.Store

	// startMu serializes Start so the running-run check and smart run insert are one step.
	startMu       sync.Mutex
	mu            sync.Mutex
	closed        bool
	life          context.Context
	endLife       context.CancelFunc
	smart         map[string]*bgRun
	bg            map[string]*bgRun
	launches      map[string]launch
	agentLaunches map[string]agentLaunch
	agentTerms    map[string]func() // terminal id to release of its agent settings files
	server        *agentmcp.Server
	smartWait     sync.WaitGroup
	bgWait        sync.WaitGroup
	// keepOnQuit says a quit leaves runner runs running (Keep running); BeginQuit sets it.
	keepOnQuit bool
	// adopting are the runs the runner kept through the last quit, started by StartAdopted.
	adopting []*adoptedRun

	tailMu sync.Mutex
	tails  map[string]*termTail
	// terms maps a terminal script's terminal id to its run id while the run lives, so the quit
	// gate counts it.
	terms map[string]string

	waiters map[string]map[chan struct{}]struct{}

	// restore offers to rerun what the last quit or crash ended, for one app session.
	restore restoreOffer
}

var _ terminal.ScriptLauncher = (*Service)(nil)

func (s *Service) hermetic() bool { return s.Hermetic == nil || s.Hermetic() }

func (s *Service) llmPrompts() llmprompts.Source {
	if s.LlmPrompts == nil {
		return llmprompts.Defaults()
	}
	return s.LlmPrompts
}

func (s *Service) now() int64 {
	if s.Now != nil {
		return s.Now().UnixMilli()
	}
	return time.Now().UnixMilli()
}

func (s *Service) emit(r Run) {
	if s.Emit != nil {
		s.Emit(r)
	}
}

// BeginAgent consumes ResumeCommand's token, binds the launch's settings files to the terminal
// (removed on exit) and returns the launch env.
func (s *Service) BeginAgent(token, command, terminalID string) ([]string, error) {
	l, ok := s.takeAgentLaunch(token, command)
	if !ok {
		return nil, ipcerr.T(ipcerr.CodeConflict, "backend.core.scriptRun.expired.body", nil)
	}
	s.bindAgentRelease(terminalID, l.release)
	return l.env, nil
}

// A blocked folder records a failed run too, so the attempt shows in the runs list.
func (s *Service) Begin(scriptID, terminalID, token string) (terminal.ScriptLaunch, error) {
	rec, err := s.Scripts.Get(scriptID)
	if err != nil {
		return terminal.ScriptLaunch{}, ipcerr.InternalErr(err)
	}
	if rec == nil {
		return terminal.ScriptLaunch{}, ipcerr.T(ipcerr.CodeNotFound, "automations.script.gone.error", nil)
	}
	dir, command, trigger := scripts.ResolveDir(*rec, s.Home), rec.Command, TriggerTerminal
	var env []string
	var params []RunParam
	var ade *RunADE
	var mask *secrets.Masker
	if token != "" {
		l, ok := s.takeLaunch(token, scriptID)
		if !ok {
			return terminal.ScriptLaunch{}, ipcerr.T(ipcerr.CodeConflict, "backend.core.scriptRun.expired.body", nil)
		}
		dir, command, env, params, trigger, ade, mask = l.dir, l.command, l.env, l.params, l.trigger, l.ade, l.mask
	} else if rec.Environment != "" && rec.Environment != scripts.EnvOff {
		// A launch without a planned run still reads the script's environment.
		p, err := s.plan(s.lifeCtx(), RunArgs{ScriptID: scriptID}, planOpts{informational: true})
		if err != nil {
			return terminal.ScriptLaunch{}, err
		}
		if p.preview.Blocker != "" {
			return terminal.ScriptLaunch{}, ipcerr.BadRequest(p.preview.Blocker)
		}
		env, mask = p.envList, p.mask
	}
	now := s.now()
	run := Run{
		ID: ids.NewID(), ScriptID: rec.ID, ScriptName: rec.Name, Color: rec.Color, Kind: KindScript,
		Trigger: trigger, State: StateRunning, TerminalID: terminalID, Cwd: dir.Path, Command: command,
		CreatedAt: now, StartedAt: &now, Params: params,
	}
	if ade != nil {
		run.TaskID, run.TaskTitle, run.BranchID, run.BranchLabel = ade.TaskID, ade.TaskTitle, ade.BranchID, ade.BranchLabel
	}
	if err := scripts.PrepareDir(dir); err != nil {
		o := runoutcome.ForProcess(runoutcome.Process{End: runoutcome.EndStartErr, Err: err})
		run.State, run.Outcome, run.FinishedAt = string(o.Status), &o, &now
		s.record(run)
		return terminal.ScriptLaunch{}, ipcerr.BadRequest(err.Error())
	}
	if err := s.Runs.Insert(run); err != nil {
		return terminal.ScriptLaunch{}, ipcerr.InternalErr(err)
	}
	s.emit(run)
	s.tailMu.Lock()
	if s.tails == nil {
		s.tails = map[string]*termTail{}
	}
	s.tails[terminalID] = &termTail{tail: termtext.NewTail(termTailBytes), mask: mask}
	s.markTerm(terminalID, run.ID)
	s.tailMu.Unlock()
	return terminal.ScriptLaunch{RunID: run.ID, Cwd: dir.Path, Command: command, Env: env}, nil
}

// markTerm tracks a live terminal run; the caller holds tailMu.
func (s *Service) markTerm(terminalID, runID string) {
	if s.terms == nil {
		s.terms = map[string]string{}
	}
	s.terms[terminalID] = runID
}

// Adopt takes over a terminal script run whose runner session outlived the last process. Its secret
// mask died with that process, so a failure records no output tail: never unmasked output.
func (s *Service) Adopt(run Run) {
	s.tailMu.Lock()
	s.markTerm(run.TerminalID, run.ID)
	s.tailMu.Unlock()
}

func (s *Service) record(run Run) bool {
	if err := s.Runs.Insert(run); err != nil {
		slog.Warn("scriptruns: record run", "scope", "scriptruns", "err", err)
		return false
	}
	s.emit(run)
	s.purge()
	return true
}

func (s *Service) purge() {
	if err := s.Runs.Purge(); err != nil {
		slog.Warn("scriptruns: purge", "scope", "scriptruns", "err", err)
	}
}

func (s *Service) finish(run *Run, err error) {
	if err != nil {
		slog.Warn("scriptruns: finish run", "scope", "scriptruns", "err", err)
		return
	}
	if run == nil {
		return
	}
	s.emit(*run)
	s.purge()
	s.wake(run.ID)
}

func (s *Service) Failed(runID string, err error) {
	if run, gerr := s.Runs.Get(runID); gerr == nil {
		s.takeTail(run.TerminalID)
	}
	o := runoutcome.ForProcess(runoutcome.Process{End: runoutcome.EndStartErr, Err: err})
	run, ferr := s.Runs.FinishByRun(runID, o, s.now())
	s.finish(run, ferr)
}

// Exited records how the run's session ended; a second call for it is a no-op.
func (s *Service) Exited(terminalID string, code int, cause terminal.CloseCause) {
	if s.releaseAgent(terminalID) {
		return // a Continue in terminal session: no run row follows it
	}
	p := runoutcome.Process{Kind: runoutcome.KindScript, ExitCode: code, App: s.App}
	switch cause {
	case terminal.CauseUser:
		p.End = runoutcome.EndUser
	case terminal.CauseWindow:
		p.End = runoutcome.EndWindow
	case terminal.CauseQuit:
		p.End = runoutcome.EndQuit
	}
	o := runoutcome.ForProcess(p)
	if tt := s.takeTail(terminalID); tt != nil && o.Status == runoutcome.StatusFailed {
		o = o.WithOutputTail(tt.tail.Lines(termTailLines))
		o = maskOutcome(o, tt.mask)
	}
	run, err := s.Runs.FinishByTerminal(terminalID, o, s.now())
	s.finish(run, err)
}

func (s *Service) Output(terminalID string, b []byte) {
	s.tailMu.Lock()
	t := s.tails[terminalID]
	s.tailMu.Unlock()
	if t != nil {
		t.tail.Write(b)
	}
}

// termTail is a terminal run's output ring plus the mask its failure tail passes through.
type termTail struct {
	tail *termtext.Tail
	mask *secrets.Masker
}

// takeTail ends the terminal's tracking: its tail comes back, and the run no longer counts as live.
func (s *Service) takeTail(terminalID string) *termTail {
	s.tailMu.Lock()
	defer s.tailMu.Unlock()
	t := s.tails[terminalID]
	delete(s.tails, terminalID)
	delete(s.terms, terminalID)
	return t
}

func (s *Service) List(limit int, taskID string) ([]Run, error) {
	if limit <= 0 || limit > keepFinished {
		limit = keepFinished
	}
	if taskID != "" {
		return s.Runs.ListByTask(taskID, limit)
	}
	return s.Runs.List(limit)
}

func (s *Service) Get(id string) (Run, error) { return s.Runs.Get(id) }

func (s *Service) Stop(id string) error {
	run, err := s.Runs.Get(id)
	if err != nil {
		return err
	}
	if run.State == StateWaiting {
		s.skipWaiting(skipByID, id, "stopped by you", runoutcome.SourceUser)
		return nil
	}
	if run.State != StateRunning {
		return nil
	}
	switch {
	case run.Kind == KindSmart:
		s.stopSmart(id)
	case run.TerminalID == "":
		s.stopHeadless(id)
	default:
		s.Registry.Close(run.TerminalID)
	}
	return nil
}

// ResolveDir previews where a saved script runs; an empty id answers the app home as Base.
func (s *Service) ResolveDir(scriptID string) (scripts.Dir, error) {
	if scriptID == "" {
		return scripts.Dir{Mode: scripts.DirModeKira, Base: s.Home}, nil
	}
	rec, err := s.Scripts.Get(scriptID)
	if err != nil {
		return scripts.Dir{}, err
	}
	if rec == nil {
		return scripts.Dir{}, fmt.Errorf("scriptruns: resolve dir %s: %w", scriptID, sql.ErrNoRows)
	}
	return scripts.ResolveDir(*rec, s.Home), nil
}

// Recover ends every run the previous process left running or waiting, except the keep ids: runs
// whose terminal reattached. Call before bound services register.
func (s *Service) Recover(keep ...string) error {
	o := runoutcome.ForProcess(runoutcome.Process{End: runoutcome.EndRestart, App: s.App})
	runs, err := s.Runs.FailRunning(o, s.now(), keep)
	if err != nil {
		return err
	}
	for _, r := range runs {
		s.emit(r)
	}
	ids, err := s.Runs.TakeRestore()
	if err != nil {
		return err
	}
	s.restore.set(ids)
	s.skipWaiting(skipAll, "", "Kira "+s.App+" closed before you answered", runoutcome.SourceRestart)
	return s.Runs.Purge()
}

func IsCallerError(err error) bool { return errors.Is(err, sql.ErrNoRows) }

// lifeCtx lives until Close, so a quit cancels a slow `claude mcp list` planning waits on.
func (s *Service) lifeCtx() context.Context {
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.life == nil {
		s.life, s.endLife = context.WithCancel(context.Background())
		if s.closed {
			s.endLife()
		}
	}
	return s.life
}
