package scriptruns

import (
	"context"
	"errors"
	"log/slog"
	"maps"
	"os"
	"path/filepath"
	"slices"
	"strconv"
	"sync"

	"github.com/kirathecat/kira-studio/internal/agentcfg"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/loginshell"
	"github.com/kirathecat/kira-studio/internal/runoutcome"
	"github.com/kirathecat/kira-studio/internal/scripts"
	"github.com/kirathecat/kira-studio/internal/secrets"
)

// How a background (smart or headless) run was ended from outside, set before its context is
// cancelled.
const (
	endNone = iota
	endUser
	endQuit
)

type bgRun struct {
	cancel context.CancelFunc
	mu     sync.Mutex
	end    int
}

func (r *bgRun) stop(end int) {
	r.mu.Lock()
	if r.end == endNone {
		r.end = end
	}
	r.mu.Unlock()
	r.cancel()
}

func (r *bgRun) endedBy() int {
	r.mu.Lock()
	defer r.mu.Unlock()
	return r.end
}

func (s *Service) mcpServer() *agentmcp.Server {
	if s.server == nil {
		opts := agentmcp.Options{
			Dir: filepath.Join(s.Home, "automations-mcp"), OnFinish: s.recordFinish, Prompts: s.llmPrompts(),
			Store: s.GrantStore, Provider: s.grantProvider,
		}
		if s.ADE != nil {
			opts.Space = s.ADE.Tools()
			opts.SandboxGit = s.ADE.SandboxGit()
		}
		s.server = agentmcp.NewServer(opts)
	}
	return s.server
}

// MCPPort is the loopback port of the smart runs' MCP server, 0 while it is not running.
func (s *Service) MCPPort() int {
	s.mu.Lock()
	srv := s.server
	s.mu.Unlock()
	if srv == nil {
		return 0
	}
	return srv.Port()
}

// recordFinish stores the agent's finish call on the run row: a run adopted after an update
// settles with what was reported before it.
func (s *Service) recordFinish(runID string, f agentmcp.Finish) {
	if err := s.Runs.SetFinish(runID, f); err != nil {
		slog.Warn("scriptruns: store finish", "scope", "scriptruns", "run", runID, "err", err)
	}
}

// grantProvider resolves the provider of a stored grant.
func (s *Service) grantProvider(id string) harness.Provider {
	p, err := s.agentFor(id)
	if err != nil {
		return nil
	}
	return p
}

func (s *Service) startSmart(p *planned) (Started, error) {
	return s.launchSmart(p, s.newRun(p, nil), false)
}

// launchSmart runs a smart script headless. existing means run is a waiting row to turn running.
func (s *Service) launchSmart(p *planned, run Run, existing bool) (Started, error) {
	runID, sessionID := run.ID, run.SessionID
	ctx, cancel := context.WithCancel(context.Background())
	sr := &bgRun{cancel: cancel}

	s.mu.Lock()
	switch {
	case s.closed:
		s.mu.Unlock()
		cancel()
		return Started{}, ipcerr.T(ipcerr.CodeUnavailable, "backend.core.scriptRun.closing.body", map[string]string{"app": s.App})
	case len(s.smart) >= maxSmartRuns:
		s.mu.Unlock()
		cancel()
		return Started{}, ipcerr.T(ipcerr.CodeConflict, "backend.core.scriptRun.smartCap.body", map[string]string{"max": strconv.Itoa(maxSmartRuns)})
	}
	if s.smart == nil {
		s.smart = map[string]*bgRun{}
	}
	s.smart[runID] = sr
	s.smartWait.Add(1)
	s.mu.Unlock()
	abandon := func() {
		cancel()
		s.mu.Lock()
		delete(s.smart, runID)
		s.mu.Unlock()
		s.smartWait.Done()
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
	s.mu.Lock()
	srv := s.mcpServer()
	s.mu.Unlock()
	contextFile, err := s.contextFile()
	if err != nil {
		abandon()
		return Started{}, ipcerr.InternalErr(err)
	}
	sbx, err := s.prepareSandbox(ctx, p, runID, srv.Port(), contextFile)
	if err != nil {
		abandon()
		return Started{}, ipcerr.InternalErr(err)
	}
	ticked, err := s.Servers.Wire(ctx, agentcfg.Launch{Provider: p.agent, Kind: harness.LaunchHeadless, Dir: s.mcpDir(), Stem: runID}, p.mcp)
	if err != nil {
		sbx.cleanup()
		abandon()
		return Started{}, ipcerr.BadRequest(err.Error())
	}
	maskVals := append(slices.Clone(p.secretVals), ticked.Secrets...)
	port, placed := s.smartPlacement(ctx, p, sbx)
	placed = placed && s.sealMask(runID, maskVals)
	grant := agentmcp.Grant{RunID: runID, TaskID: run.TaskID, Space: run.TaskID != "", Role: agentmcp.RoleStep, Agent: p.agent}
	if placed {
		grant.RunnerPort = port
	}
	releaseTarget := func() {}
	if sbx != nil && p.preview.ADE != nil {
		if rel, err := s.ADE.SandboxTarget(runID, p.preview.ADE.BranchID, p.dir.Path); err == nil {
			grant.Sandbox, releaseTarget = &agentmcp.SandboxGrant{Push: true}, rel
		}
	}
	cfg, releaseGrant, err := srv.Register(grant)
	if err != nil {
		s.dropMask(runID)
		ticked.Release()
		releaseTarget()
		sbx.cleanup()
		abandon()
		return Started{}, ipcerr.InternalErr(err)
	}
	if err := s.begin(run, existing); err != nil {
		s.dropMask(runID)
		ticked.Release()
		releaseGrant()
		releaseTarget()
		sbx.cleanup()
		abandon()
		return Started{}, err
	}

	agent := p.agent
	spec, timeoutText := s.smartSpec(p, sessionID, cfg, contextFile, ticked)
	mask := secrets.NewMasker(maskVals...)
	spec = s.applySandbox(spec, sbx, agent)
	go func() {
		defer s.smartWait.Done()
		sink := newLogSink(s, runID, mask)
		if placed {
			spec.Spawner = s.Runner.NewScriptRun(runID, s.detachFor(sr), sink.gapLine)
		}
		s.noticeSandbox(sink, sbx)
		var res *harness.Result
		var stopWatch func()
		exit, runErr := p.headless.RunHeadless(ctx, spec, harness.Handler{
			OnLine:   func(l harness.Line) { sink.add(l.Stream, l.Text) },
			OnResult: func(r harness.Result) { res = &r },
			OnStart:  func(pid int) { stopWatch = s.watchSandbox(sbx, runID, sink, pid) },
			OnSessionID: func(id string) {
				if err := s.Runs.SetSessionID(runID, id); err != nil {
					slog.Warn("scriptruns: store session id", "scope", "scriptruns", "run", runID, "err", err)
					return
				}
				if r, err := s.Runs.Get(runID); err == nil {
					s.emit(r)
				}
			},
		})
		if stopWatch != nil {
			stopWatch()
		}
		sink.flush()
		if errors.Is(runErr, harness.ErrDetached) {
			// Quit keeps the run: the agent lives on with its MCP grant and config files;
			// the next process adopts it.
			cancel()
			s.leaveSmart(runID)
			return
		}
		ticked.Release()
		releaseGrant()
		releaseTarget()
		sbx.cleanup()
		out := decide(decision{
			finish: s.takeFinishPtr(runID), res: res, exit: exit, runErr: runErr, end: sr.endedBy(),
			agent: runoutcome.AgentOf(agent), timeout: timeoutText, budget: p.smart.MaxBudgetUSD, app: s.App, lastErr: sink.lastStderr(), resumeLost: p.resume != "" && p.headless.ResumeLost(sink.lastStderr()),
		})
		out = sbx.outcome(out)
		cancel()
		s.endSmart(runID, out, mask, p.release)
	}()
	return Started{RunID: runID}, nil
}

// smartSpec is the headless launch of a smart run and the text of its timeout.
func (s *Service) smartSpec(p *planned, sessionID, cfg, contextFile string, ticked agentcfg.Ticked) (harness.HeadlessSpec, string) {
	pv := p.preview
	timeout, timeoutText := p.smart.TimeoutDuration(), p.smart.Timeout
	if s.SmartTimeout > 0 {
		timeout, timeoutText = s.SmartTimeout, s.SmartTimeout.String()
	}
	env := p.headless.ScrubEnv(loginshell.ScrubGitEnv(os.Environ()))
	env = append(env, "GIT_TERMINAL_PROMPT=0")
	env = append(env, p.envList...)
	spec := harness.HeadlessSpec{
		Dir: p.dir.Path, Prompt: p.sent, SessionID: sessionID, Resume: p.resume, MCPConfigs: []string{cfg},
		Model: p.smart.Model, MaxBudgetUSD: p.smart.MaxBudgetUSD, Tools: pv.Tools, AllowedTools: pv.Allowed,
		Isolated: true, UserMCP: ticked.UserMCP, GrantMCP: []string{agentmcp.ServerName}, Timeout: timeout, Env: env,
		ContextFile: contextFile, Hermetic: s.hermetic() && len(ticked.UserMCP) == 0,
	}
	if ticked.MCPConfig != "" {
		spec.MCPConfigs = append(spec.MCPConfigs, ticked.MCPConfig)
	}
	return spec, timeoutText
}

// smartPlacement says whether a smart run goes to the runner, and the port of the runner's MCP
// proxy. Its end needs only the output the runner journals: a sandboxed run, a provider that cannot
// read its output back or a prompt too long for the start frame stays in process.
func (s *Service) smartPlacement(ctx context.Context, p *planned, sbx *smartSandbox) (int, bool) {
	if sbx != nil || len(p.sent) > harness.PromptMax || s.GrantStore == nil {
		return 0, false
	}
	if _, ok := harness.StreamerOf(p.agent); !ok {
		return 0, false
	}
	port, ok := s.runnerPort(ctx)
	return port, ok && port != 0
}

// endSmart records how a smart run ended and frees what it held.
func (s *Service) endSmart(runID string, out runoutcome.Outcome, mask *secrets.Masker, release func()) {
	done, ferr := s.Runs.FinishByRun(runID, maskOutcome(out, mask), s.now())
	if release != nil {
		release()
	}
	s.dropMask(runID)
	s.mu.Lock()
	delete(s.smart, runID)
	s.mu.Unlock()
	s.finish(done, ferr)
}

func (s *Service) takeFinishPtr(runID string) *agentmcp.Finish {
	f, ok, err := s.Runs.TakeFinish(runID)
	if err != nil {
		slog.Warn("scriptruns: read finish", "scope", "scriptruns", "run", runID, "err", err)
	}
	if !ok {
		return nil
	}
	return &f
}

func (s *Service) stopSmart(id string) {
	s.mu.Lock()
	sr := s.smart[id]
	s.mu.Unlock()
	if sr != nil {
		sr.stop(endUser)
	}
}

func (s *Service) stopHeadless(id string) {
	s.mu.Lock()
	br := s.bg[id]
	s.mu.Unlock()
	if br != nil {
		br.stop(endUser)
	}
}

// LiveIDs are the smart, headless and terminal runs in flight, sorted.
func (s *Service) LiveIDs() []string {
	s.mu.Lock()
	ids := slices.Concat(slices.Collect(maps.Keys(s.smart)), slices.Collect(maps.Keys(s.bg)))
	s.mu.Unlock()
	s.tailMu.Lock()
	ids = slices.AppendSeq(ids, maps.Values(s.terms))
	s.tailMu.Unlock()
	slices.Sort(ids)
	return ids
}

// StopAll stops every smart, headless and terminal run in flight, each recorded as stopped by you.
func (s *Service) StopAll() error {
	ids := s.LiveIDs()
	errs := make([]error, 0, len(ids))
	for _, id := range ids {
		errs = append(errs, s.Stop(id))
	}
	return errors.Join(errs...)
}

// Close ends every smart and headless run as interrupted by the quit and waits until each is
// recorded.
func (s *Service) Close() {
	s.mu.Lock()
	s.closed = true
	if s.endLife != nil {
		s.endLife()
	}
	runs := make([]*bgRun, 0, len(s.smart)+len(s.bg))
	for _, r := range s.smart {
		runs = append(runs, r)
	}
	for _, r := range s.bg {
		runs = append(runs, r)
	}
	srv := s.server
	s.mu.Unlock()
	s.releaseAllAgents()
	for _, r := range runs {
		r.stop(endQuit)
	}
	s.smartWait.Wait()
	s.bgWait.Wait()
	if srv != nil {
		if err := srv.Close(); err != nil {
			slog.Warn("scriptruns: close report server", "scope", "scriptruns", "err", err)
		}
	}
}

type decision struct {
	finish  *agentmcp.Finish
	res     *harness.Result
	exit    harness.Exit
	runErr  error
	end     int
	timeout string
	budget  float64
	app     string
	agent   runoutcome.Agent
	lastErr string
	// resumeLost says the run resumed an earlier agent session that no longer exists.
	resumeLost bool
}

// decide maps how a smart run ended to its outcome: the first matching row wins.
func decide(d decision) runoutcome.Outcome {
	code := d.exit.Code
	var out runoutcome.Outcome
	switch {
	case d.end == endUser:
		out = runoutcome.ForProcess(runoutcome.Process{End: runoutcome.EndUser})
	case d.end == endQuit:
		out = runoutcome.ForProcess(runoutcome.Process{End: runoutcome.EndQuit, App: d.app})
	case d.finish != nil:
		out = runoutcome.Outcome{Source: runoutcome.SourceAgent, Reported: true, Summary: d.finish.Summary, ExitCode: &code}
		switch d.finish.Status {
		case "done":
			out.Status = runoutcome.StatusDone
		case "needs_input":
			out.Status, out.Reason = runoutcome.StatusBlocked, firstNonEmpty(d.finish.Reason, d.finish.Summary)
		default:
			out.Status = runoutcome.StatusFailed
			out.Reason = firstNonEmpty(d.finish.Reason, d.finish.Summary, "the agent reported failure without a reason")
		}
	case d.resumeLost:
		out = runoutcome.ForProcess(runoutcome.Process{Agent: d.agent, End: runoutcome.EndResumeLost})
	case resultEnds(d):
		out, _ = agentmcp.ResultOutcome(d.agent, d.res, code, d.budget)
	default:
		p := runoutcome.Process{Agent: d.agent, Kind: runoutcome.KindAgent, ExitCode: code, Timeout: d.timeout}
		switch {
		case d.runErr != nil:
			p.End, p.Err = runoutcome.EndStartErr, d.runErr
		case d.exit.TimedOut:
			p.End = runoutcome.EndTimeout
		}
		out = runoutcome.ForProcess(p)
	}
	out = agentmcp.ApplyResult(out, d.res)
	return out.WithLastError(d.lastErr)
}

func resultEnds(d decision) bool {
	_, ok := agentmcp.ResultOutcome(d.agent, d.res, d.exit.Code, d.budget)
	return ok
}

func firstNonEmpty(vals ...string) string { return agentmcp.FirstNonEmpty(vals...) }
