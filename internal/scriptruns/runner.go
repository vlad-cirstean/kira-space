package scriptruns

import (
	"context"
	"errors"
	"log/slog"
	"os"
	"path/filepath"
	"slices"
	"time"

	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/linewriter"
	"github.com/kirathecat/kira-studio/internal/procgroup"
	"github.com/kirathecat/kira-studio/internal/runoutcome"
	"github.com/kirathecat/kira-studio/internal/scripts"
	"github.com/kirathecat/kira-studio/internal/secrets"
)

// RunnerHost is the local kira-runner as background script runs see it.
type RunnerHost interface {
	// NewScriptRun is the runner session of one headless or smart run, keyed by its run id. detach
	// says whether a cancelled context is a quit that leaves the child running; onGap runs once
	// when the runner lost output the run had not read.
	NewScriptRun(runID string, detach func(context.Context) bool, onGap func()) harness.Reattachable
	// ScriptMCPPort is the port of the runner's proxy for the smart runs' MCP server; ok is false
	// when the runner does not answer.
	ScriptMCPPort(ctx context.Context) (port int, ok bool)
	// HeldScripts lists the script runs whose session the runner still holds.
	HeldScripts(ctx context.Context) ([]string, error)
	// DropRun forgets a run's session: nothing follows it.
	DropRun(ctx context.Context, runID string)
}

// BeginQuit sets what a quit does to runner runs: stopAll ends them, else they keep running.
// Call it before Close.
func (s *Service) BeginQuit(stopAll bool) {
	s.mu.Lock()
	s.keepOnQuit = !stopAll
	s.mu.Unlock()
}

// detachFor says a cancelled run context is a quit in keep mode (never a stop or a timeout), so the
// runner child lives on.
func (s *Service) detachFor(br *bgRun) func(context.Context) bool {
	return func(context.Context) bool {
		s.mu.Lock()
		keep := s.keepOnQuit
		s.mu.Unlock()
		return keep && br.endedBy() == endQuit
	}
}

// runnerPort is where a run is placed: the proxy port of the runner, ok false keeps it in process
// (no runner, or it does not answer).
func (s *Service) runnerPort(ctx context.Context) (int, bool) {
	if s.Runner == nil || s.Masks == nil || !s.Masks.Status().Available {
		return 0, false
	}
	return s.Runner.ScriptMCPPort(ctx)
}

// sealMask seals a run's secret values; false keeps the run in process.
func (s *Service) sealMask(runID string, vals []string) bool {
	if err := secrets.SealMask(s.Masks, runID, vals); err != nil {
		slog.Warn("scriptruns: seal run mask", "scope", "scriptruns", "run", runID, "err", err)
		return false
	}
	return true
}

func (s *Service) dropMask(runID string) {
	if s.Masks == nil {
		return
	}
	if err := secrets.DropMask(s.Masks, runID); err != nil {
		slog.Warn("scriptruns: drop run mask", "scope", "scriptruns", "run", runID, "err", err)
	}
}

// adoptedRun is a background run the runner kept through the last quit.
type adoptedRun struct {
	run  Run
	rec  *scripts.CustomScript // nil when the script was deleted since
	mask *secrets.Masker
	// hidden: the sealed mask did not open, so no output line is stored.
	hidden bool
	agent  harness.Provider // smart runs only
}

// AdoptHeld queues the runs the runner holds and this process can follow, and returns their ids for
// Recover to keep. A held session nothing can follow is dropped. Call it before Recover, then
// StartAdopted once ADE is set.
func (s *Service) AdoptHeld(ctx context.Context) []string {
	if s.Runner == nil {
		return nil
	}
	held, err := s.Runner.HeldScripts(ctx)
	if err != nil {
		slog.Warn("scriptruns: held runs", "scope", "scriptruns", "err", err)
	}
	var ids []string
	for _, id := range held {
		ad, ok := s.adoptable(id)
		if !ok {
			s.Runner.DropRun(ctx, id)
			s.dropMask(id)
			continue
		}
		s.adopting = append(s.adopting, ad)
		ids = append(ids, id)
	}
	return ids
}

// adoptable resolves what following run id needs: a running row that owns no terminal and, for a
// smart run, a provider that reads its output back.
func (s *Service) adoptable(id string) (*adoptedRun, bool) {
	run, err := s.Runs.Get(id)
	if err != nil || run.State != StateRunning || run.TerminalID != "" {
		return nil, false
	}
	ad := &adoptedRun{run: run}
	if rec, err := s.Scripts.Get(run.ScriptID); err == nil {
		ad.rec = rec
	}
	if run.Kind == KindSmart {
		agent, err := s.agentFor(run.Provider)
		if err != nil {
			return nil, false
		}
		if _, ok := harness.HeadlessOf(agent); !ok {
			return nil, false
		}
		if _, ok := harness.StreamerOf(agent); !ok {
			return nil, false
		}
		ad.agent = agent
	}
	switch {
	case s.Masks == nil:
		ad.hidden = true
	default:
		mask, err := secrets.OpenMask(s.Masks, id)
		if err != nil {
			slog.Warn("scriptruns: open run mask", "scope", "scriptruns", "run", id, "err", err)
			ad.hidden = true
		}
		ad.mask = mask
	}
	return ad, true
}

// AdoptedIDs are the runs AdoptHeld queued and StartAdopted has not started.
func (s *Service) AdoptedIDs() []string {
	ids := make([]string, len(s.adopting))
	for i, ad := range s.adopting {
		ids[i] = ad.run.ID
	}
	return ids
}

// StartAdopted follows each adopted run to its end in the background; Close waits for them.
func (s *Service) StartAdopted() {
	for _, ad := range s.adopting {
		if ad.run.Kind == KindSmart {
			s.followSmart(ad)
		} else {
			s.followHeadless(ad)
		}
	}
	s.adopting = nil
}

// PruneMasks drops the sealed mask of every run not in keep: nothing follows it.
func (s *Service) PruneMasks(keep []string) {
	if s.Masks == nil {
		return
	}
	owners, err := secrets.MaskOwners(s.Masks)
	if err != nil {
		slog.Warn("scriptruns: list run masks", "scope", "scriptruns", "err", err)
		return
	}
	for _, o := range owners {
		if !slices.Contains(keep, o) {
			s.dropMask(o)
		}
	}
}

// remaining is what is left of a run's limit counted from its start; a run past it times out at
// once.
func (s *Service) remaining(run Run, limit time.Duration) time.Duration {
	if run.StartedAt != nil {
		limit -= time.Duration(s.now()-*run.StartedAt) * time.Millisecond
	}
	return max(limit, time.Millisecond)
}

// reclaim takes the board's worktree claim a worktree-mode run held before the quit. A refusal is
// logged and the run is followed anyway.
func (s *Service) reclaim(ad *adoptedRun) func() {
	if s.ADE == nil || ad.rec == nil || ad.run.BranchID == "" || scripts.ResolveDir(*ad.rec, s.Home).Mode != scripts.DirModeWorktree {
		return nil
	}
	release, err := s.ADE.ClaimWorktree(context.Background(), ad.run.BranchID, ad.run.ScriptName)
	if err != nil {
		slog.Warn("scriptruns: reclaim worktree", "scope", "scriptruns", "run", ad.run.ID, "err", err)
		return nil
	}
	return release
}

// headlessLimit is the limit of an adopted normal script, from its current definition.
func (s *Service) headlessLimit(ad *adoptedRun) (time.Duration, string) {
	text := scripts.DefaultScheduleTimeout
	limit := scripts.Schedule{}.TimeoutDuration()
	switch rec := ad.rec; {
	case rec == nil:
	case ad.run.Trigger == TriggerMCP:
		m := scripts.MCPAccess{}
		if rec.MCP != nil {
			m = *rec.MCP
		}
		limit, text = m.TimeoutDuration(), m.TimeoutText()
	case rec.Schedule != nil && rec.Schedule.Timeout != "":
		limit, text = rec.Schedule.TimeoutDuration(), rec.Schedule.Timeout
	}
	if s.ScheduleTimeout > 0 {
		limit, text = s.ScheduleTimeout, s.ScheduleTimeout.String()
	}
	return limit, text
}

// enrolBg tracks an adopted headless run; false once the service closed.
func (s *Service) enrolBg(id string, br *bgRun) bool {
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.closed {
		return false
	}
	if s.bg == nil {
		s.bg = map[string]*bgRun{}
	}
	s.bg[id] = br
	s.bgWait.Add(1)
	return true
}

// enrolSmart tracks an adopted smart run and returns the MCP server its grant lives on.
func (s *Service) enrolSmart(id string, sr *bgRun) (*agentmcp.Server, bool) {
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.closed {
		return nil, false
	}
	if s.smart == nil {
		s.smart = map[string]*bgRun{}
	}
	s.smart[id] = sr
	s.smartWait.Add(1)
	return s.mcpServer(), true
}

func (s *Service) leaveBg(id string) {
	s.mu.Lock()
	defer s.mu.Unlock()
	delete(s.bg, id)
}

func (s *Service) leaveSmart(id string) {
	s.mu.Lock()
	defer s.mu.Unlock()
	delete(s.smart, id)
}

func (s *Service) followHeadless(ad *adoptedRun) {
	run := ad.run
	ctx, cancel := context.WithCancel(context.Background())
	br := &bgRun{cancel: cancel}
	if !s.enrolBg(run.ID, br) {
		cancel()
		return
	}
	limit, timeoutText := s.headlessLimit(ad)
	go func() {
		defer s.bgWait.Done()
		release := s.reclaim(ad)
		sink := resumeLogSink(s, run.ID, ad.mask, ad.hidden)
		stdout := linewriter.New(func(l string) { sink.add("stdout", l) })
		stderr := linewriter.New(func(l string) { sink.add("stderr", l) })
		exit, err := s.Runner.NewScriptRun(run.ID, s.detachFor(br), sink.gapLine).Follow(ctx, procgroup.Opts{
			Stdout: stdout, Stderr: stderr, Timeout: s.remaining(run, limit), Grace: headlessGrace,
		})
		stdout.Flush()
		stderr.Flush()
		sink.flush()
		if errors.Is(err, harness.ErrDetached) {
			s.leaveBg(run.ID)
			return
		}
		out := s.headlessOutcome(run.ID, br.endedBy(), exit, err, timeoutText, runoutcome.EndRestart)
		cancel()
		s.endHeadless(run.ID, out, sink, ad.mask, release, false)
	}()
}

// followSmart reattaches a smart run: its MCP grant comes back, its output is read as a live run's
// is, and it settles through decide with the finish call stored before the quit.
func (s *Service) followSmart(ad *adoptedRun) {
	run := ad.run
	ctx, cancel := context.WithCancel(context.Background())
	sr := &bgRun{cancel: cancel}
	srv, ok := s.enrolSmart(run.ID, sr)
	if !ok {
		cancel()
		return
	}
	limit, timeoutText, budget := s.smartLimit(ad)
	streamer, _ := harness.StreamerOf(ad.agent)
	go func() {
		defer s.smartWait.Done()
		releaseGrant := func() {}
		if _, rel, err := srv.Restore(run.ID); err != nil {
			slog.Warn("scriptruns: restore run grant", "scope", "scriptruns", "run", run.ID, "err", err)
		} else {
			releaseGrant = rel
		}
		releaseClaim := s.reclaim(ad)
		sink := resumeLogSink(s, run.ID, ad.mask, ad.hidden)
		var res *harness.Result
		stdout, stderr := streamer.Streams(harness.Handler{
			OnLine:   func(l harness.Line) { sink.add(l.Stream, l.Text) },
			OnResult: func(r harness.Result) { res = &r },
			OnSessionID: func(id string) {
				if err := s.Runs.SetSessionID(run.ID, id); err != nil {
					slog.Warn("scriptruns: store session id", "scope", "scriptruns", "run", run.ID, "err", err)
				}
			},
		})
		ex, err := s.Runner.NewScriptRun(run.ID, s.detachFor(sr), sink.gapLine).Follow(ctx, procgroup.Opts{
			Stdout: stdout, Stderr: stderr, Timeout: s.remaining(run, limit), Grace: headlessGrace,
		})
		stdout.Flush()
		stderr.Flush()
		sink.flush()
		if errors.Is(err, harness.ErrDetached) {
			s.leaveSmart(run.ID)
			return
		}
		releaseGrant()
		s.removeRunFiles(run.ID)
		out := decide(decision{
			finish: s.takeFinishPtr(run.ID), res: res, exit: harness.Exit{Code: ex.Code, TimedOut: ex.TimedOut, Cancelled: ex.Cancelled},
			runErr: err, end: sr.endedBy(), agent: runoutcome.AgentOf(ad.agent), timeout: timeoutText, budget: budget, app: s.App,
			lastErr: sink.lastStderr(),
		})
		cancel()
		s.endSmart(run.ID, out, ad.mask, releaseClaim)
	}()
}

// smartLimit is the limit and budget of an adopted smart run, from its current definition.
func (s *Service) smartLimit(ad *adoptedRun) (limit time.Duration, text string, budget float64) {
	sm := scripts.Smart{}
	if ad.rec != nil && ad.rec.Smart != nil {
		sm = *ad.rec.Smart
	}
	limit, text = sm.TimeoutDuration(), sm.Timeout
	if s.SmartTimeout > 0 {
		limit, text = s.SmartTimeout, s.SmartTimeout.String()
	}
	return limit, text, sm.MaxBudgetUSD
}

// removeRunFiles deletes the MCP configs a smart run's launch wrote.
func (s *Service) removeRunFiles(runID string) {
	files, _ := fileservice.Host().Glob(filepath.Join(s.mcpDir(), runID+"*"))
	for _, f := range files {
		if err := fileservice.Host().Remove(f); err != nil && !os.IsNotExist(err) {
			slog.Warn("scriptruns: remove run file", "scope", "scriptruns", "file", f, "err", err)
		}
	}
}
