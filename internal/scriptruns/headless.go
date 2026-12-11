package scriptruns

import (
	"context"
	"errors"
	"log/slog"
	"os"
	"time"

	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/linewriter"
	"github.com/kirathecat/kira-studio/internal/loginshell"
	"github.com/kirathecat/kira-studio/internal/procgroup"
	"github.com/kirathecat/kira-studio/internal/procroots"
	"github.com/kirathecat/kira-studio/internal/runoutcome"
	"github.com/kirathecat/kira-studio/internal/scripts"
	"github.com/kirathecat/kira-studio/internal/secrets"
)

// headlessGrace is SIGTERM's grace window before SIGKILL.
const headlessGrace = 2 * time.Second

// newRun builds the run row of a planned run; an existing waiting row keeps its id and due time.
func (s *Service) newRun(p *planned, existing *Run) Run {
	now := s.now()
	run := Run{
		ID: ids.NewID(), ScriptID: p.script.ID, ScriptName: p.script.Name, Color: p.script.Color, Kind: p.script.Kind,
		Trigger: runTrigger(p), State: StateRunning, Cwd: p.dir.Path, CreatedAt: now, StartedAt: &now, Params: p.params,
	}
	if existing != nil {
		run.ID, run.CreatedAt = existing.ID, existing.CreatedAt
	}
	if p.script.Kind == scripts.KindSmart {
		pv := p.preview
		run.Model, run.SessionID, run.Prompt = pv.Model, proposedSessionID(p), p.sent
		run.ResumedFrom = p.resumedFrom
		run.Provider = p.provider
		run.Tools = RunTools{Tools: pv.Tools, AllowedTools: pv.Allowed, McpServers: pv.MCP}
	} else {
		run.Command = p.script.Command
	}
	if a := p.preview.ADE; a != nil {
		run.TaskID, run.TaskTitle, run.BranchID, run.BranchLabel = a.TaskID, a.TaskTitle, a.BranchID, a.BranchLabel
	}
	return run
}

// proposedSessionID is a smart run's starting conversation id: the resumed one, a fresh one, or ""
// for an agent that assigns its own.
func proposedSessionID(p *planned) string {
	if p.resume != "" {
		return p.resume
	}
	if _, ok := p.agent.(harness.SessionLocator); ok {
		return ""
	}
	return ids.NewID()
}

// begin stores the run as running, as a new row or the waiting row turned running; a waiting row
// answered elsewhere fails the start.
func (s *Service) begin(run Run, existing bool) error {
	if !existing {
		if err := s.Runs.Insert(run); err != nil {
			return ipcerr.InternalErr(err)
		}
		s.emit(run)
		return nil
	}
	ok, err := s.Runs.BeginWaiting(run.ID, run)
	if err != nil {
		return ipcerr.InternalErr(err)
	}
	if !ok {
		return errAnswered()
	}
	s.emit(run)
	s.closePrompt(run.ID)
	return nil
}

// startHeadless runs a normal script under the login shell, no tab or stdin, logging output;
// existing is a waiting row to turn running.
func (s *Service) startHeadless(p *planned, run Run, existing bool) (Started, error) {
	ctx, cancel := context.WithCancel(context.Background())
	br := &bgRun{cancel: cancel}
	s.mu.Lock()
	if s.closed {
		s.mu.Unlock()
		cancel()
		return Started{}, ipcerr.T(ipcerr.CodeUnavailable, "backend.core.scriptRun.closing.body", map[string]string{"app": s.App})
	}
	if s.bg == nil {
		s.bg = map[string]*bgRun{}
	}
	s.bg[run.ID] = br
	s.bgWait.Add(1)
	s.mu.Unlock()
	abandon := func() {
		cancel()
		s.mu.Lock()
		delete(s.bg, run.ID)
		s.mu.Unlock()
		s.bgWait.Done()
	}
	if err := scripts.PrepareDir(p.dir); err != nil {
		abandon()
		if !existing {
			now := s.now()
			o := runoutcome.ForProcess(runoutcome.Process{End: runoutcome.EndStartErr, Err: err})
			run.State, run.Outcome, run.FinishedAt = string(o.Status), &o, &now
			s.record(run)
		}
		return Started{}, ipcerr.BadRequest(err.Error())
	}
	if err := s.begin(run, existing); err != nil {
		abandon()
		return Started{}, err
	}
	timeout, timeoutText := p.timeout, p.timeoutText
	if s.ScheduleTimeout > 0 {
		timeout, timeoutText = s.ScheduleTimeout, s.ScheduleTimeout.String()
	}
	go func() {
		defer s.bgWait.Done()
		out, sink, detached := s.runHeadless(ctx, br, p, run.ID, timeout, timeoutText)
		cancel()
		if detached {
			// Quit keeps the run: the runner child lives on; the next process adopts it.
			s.mu.Lock()
			delete(s.bg, run.ID)
			s.mu.Unlock()
			return
		}
		s.endHeadless(run.ID, out, sink, p.mask, p.release, true)
	}()
	return Started{RunID: run.ID}, nil
}

// endHeadless records how a background script ended. An adopted run keeps no failure tail: its
// sink holds only what printed after the adopt.
func (s *Service) endHeadless(runID string, out runoutcome.Outcome, sink *logSink, mask *secrets.Masker, release func(), tail bool) {
	out = out.WithLastError(sink.lastStderr())
	if tail && out.Status == runoutcome.StatusFailed {
		out = out.WithOutputTail(sink.outputTail())
	}
	done, ferr := s.Runs.FinishByRun(runID, maskOutcome(out, mask), s.now())
	if release != nil {
		release()
	}
	s.dropMask(runID)
	s.mu.Lock()
	delete(s.bg, runID)
	s.mu.Unlock()
	s.finish(done, ferr)
}

// runHeadless runs the script and says how it ended. detached: the run is on the runner and a
// quit left it running, so it has no outcome yet.
func (s *Service) runHeadless(ctx context.Context, br *bgRun, p *planned, runID string, timeout time.Duration, timeoutText string) (out runoutcome.Outcome, sink *logSink, detached bool) {
	sink = newLogSink(s, runID, p.mask)
	shell, login := loginshell.ResolveShell(s.getenv, loginshell.IsExecutableFile)
	argv := loginshell.BuildArgv(shell, login, p.script.Command)
	env := append(append(loginshell.ScrubGitEnv(os.Environ()), "GIT_TERMINAL_PROMPT=0"), p.envList...)
	stdout := linewriter.New(func(l string) { sink.add("stdout", l) })
	stderr := linewriter.New(func(l string) { sink.add("stderr", l) })

	opts := procgroup.Opts{
		Dir: p.dir.Path, Env: env, Stdout: stdout, Stderr: stderr,
		Timeout: timeout, Grace: headlessGrace,
		OnStart: func(pid int) func() { return procroots.Scripts.Track(pid) },
	}
	var spawner harness.Spawner = harness.LocalSpawner{}
	if _, ok := s.runnerPort(ctx); ok && s.sealMask(runID, p.secretVals) {
		spawner = s.Runner.NewScriptRun(runID, s.detachFor(br), sink.gapLine)
	}
	exit, err := spawner.Run(ctx, argv, opts)
	stdout.Flush()
	stderr.Flush()
	sink.flush()
	if errors.Is(err, harness.ErrDetached) {
		return runoutcome.Outcome{}, sink, true
	}
	return s.headlessOutcome(runID, br.endedBy(), exit, err, timeoutText, runoutcome.EndStartErr), sink, false
}

// headlessOutcome maps how a normal script ended. errEnd is what a Run error means: the child never
// started, or the runner lost an adopted one.
func (s *Service) headlessOutcome(runID string, end int, exit procgroup.Exit, err error, timeoutText string, errEnd runoutcome.End) runoutcome.Outcome {
	proc := runoutcome.Process{Kind: runoutcome.KindScript, App: s.App, Timeout: timeoutText}
	if err != nil {
		proc.End, proc.Err = errEnd, err
		// A stop that landed before the process started cancelled the context, so Start fails.
		switch end {
		case endUser:
			proc.End, proc.Err = runoutcome.EndUser, nil
		case endQuit:
			proc.End, proc.Err = runoutcome.EndQuit, nil
		}
		return runoutcome.ForProcess(proc)
	}
	if exit.Incomplete {
		slog.Warn("script: output may be incomplete", "scope", "scriptruns", "run", runID)
	}
	switch end {
	case endUser:
		proc.End = runoutcome.EndUser
	case endQuit:
		proc.End = runoutcome.EndQuit
	case endNone:
		if exit.TimedOut {
			proc.End = runoutcome.EndTimeout
		} else {
			proc.ExitCode = exit.Code
		}
	}
	return runoutcome.ForProcess(proc)
}
