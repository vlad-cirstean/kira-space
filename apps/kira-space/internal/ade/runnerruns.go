package ade

import (
	"context"
	"errors"
	"log/slog"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/procgroup"
	"github.com/kirathecat/kira-studio/internal/runoutcome"
	"github.com/kirathecat/kira-studio/internal/secrets"
)

// runnerRun is a headless run placed on the kira-runner.
type runnerRun struct {
	h             harness.Reattachable
	agent, dbPort int
}

// The accessors answer for a run that stays local (nil).
func (r *runnerRun) agentPort() int {
	if r == nil {
		return 0
	}
	return r.agent
}

func (r *runnerRun) dbPorts() int {
	if r == nil {
		return 0
	}
	return r.dbPort
}

func (r *runnerRun) launcher() harness.Spawner {
	if r == nil {
		return nil
	}
	return r.h
}

// runnerRunFor places a plain step run on the runner: not a rebase, review round, smart step or
// sandboxed run, whose end needs state only this process holds. A provider that cannot read its
// output back (harness.Streamer) or a runner that does not answer keeps a Local run local. A host
// task's run never does: it is refused, since this machine lacks the host's worktree and
// environment.
func (b *TaskBoard) runnerRunFor(ctx context.Context, run model.AdeRun, l agentLaunch, space bool, sbx *sandboxRun) (*runnerRun, error) {
	host, err := b.hostOfTask(run.TaskID)
	if err != nil {
		return nil, err
	}
	if host != "" {
		return b.hostRunFor(ctx, run, host, l, space, sbx)
	}
	if b.deps.AgentRunner == nil || !space || l.smart != nil || sbx.on() || len(l.prompt) > harness.PromptMax {
		return nil, nil
	}
	if _, ok := harness.StreamerOf(l.agent); !ok {
		return nil, nil
	}
	agent, db := b.runnerPorts(ctx, l.agent.ID())
	if agent == 0 {
		return nil, nil
	}
	return &runnerRun{h: b.deps.AgentRunner.NewRun(run.ID, b.detachRun), agent: agent, dbPort: db}, nil
}

// hostRunFor is the run of a host task on its host's runner, or the refusal of a run that cannot
// use it.
func (b *TaskBoard) hostRunFor(ctx context.Context, run model.AdeRun, host string, l agentLaunch, space bool, sbx *sandboxRun) (*runnerRun, error) {
	switch {
	case !space:
		return nil, notOnHost("A run outside Kira Space")
	case l.smart != nil:
		return nil, notOnHost("A smart step")
	case sbx.on():
		return nil, notOnHost("The agent sandbox")
	case len(l.prompt) > harness.PromptMax:
		return nil, notOnHost("A step prompt over 512 KiB")
	}
	if _, ok := harness.StreamerOf(l.agent); !ok {
		return nil, notOnHost("This agent")
	}
	rh, agent, db, err := b.hostPorts(ctx, host, l.agent.ID())
	if err != nil {
		return nil, err
	}
	return &runnerRun{h: rh.NewRun(run.ID, b.detachRun), agent: agent, dbPort: db}, nil
}

// detachRun says a cancelled run context is the app quitting, not a stop: the child lives on.
func (b *TaskBoard) detachRun(ctx context.Context) bool {
	_, stopped := stopOutcome(ctx)
	return b.ctx.Err() != nil && !stopped
}

// adoptedRun is a headless run the runner kept through the last quit.
type adoptedRun struct {
	run     model.AdeRun
	session model.AdeSession
	agent   harness.Provider
	// script marks a script step run: no agent, no session row.
	script bool
	// release ends the restored MCP grants; set by RestoreRunnerGrants.
	release func()
}

type adoptedRuns struct {
	mu     sync.Mutex
	byID   map[string]*adoptedRun   // by run id
	setups map[string]*adoptedSetup // by branch id
	// setupSeen outlives takeSetups: the mask prune reads it after the setups are followed.
	setupSeen []string
}

func (a *adoptedRuns) addSetup(s *adoptedSetup) {
	a.mu.Lock()
	defer a.mu.Unlock()
	if a.setups == nil {
		a.setups = map[string]*adoptedSetup{}
	}
	a.setups[s.branch.ID] = s
	a.setupSeen = append(a.setupSeen, s.branch.ID)
}

// takeSetups empties the setup set.
func (a *adoptedRuns) takeSetups() []*adoptedSetup {
	a.mu.Lock()
	defer a.mu.Unlock()
	out := make([]*adoptedSetup, 0, len(a.setups))
	for _, s := range a.setups {
		out = append(out, s)
	}
	a.setups = nil
	return out
}

func (a *adoptedRuns) seenSetups() []string {
	a.mu.Lock()
	defer a.mu.Unlock()
	return slices.Clone(a.setupSeen)
}

func (a *adoptedRuns) setupBranchIDs() []string {
	a.mu.Lock()
	defer a.mu.Unlock()
	ids := make([]string, 0, len(a.setups))
	for id := range a.setups {
		ids = append(ids, id)
	}
	return ids
}

func (a *adoptedRuns) add(r *adoptedRun) {
	a.mu.Lock()
	defer a.mu.Unlock()
	if a.byID == nil {
		a.byID = map[string]*adoptedRun{}
	}
	a.byID[r.run.ID] = r
}

// take empties the set.
func (a *adoptedRuns) take() []*adoptedRun {
	a.mu.Lock()
	defer a.mu.Unlock()
	out := make([]*adoptedRun, 0, len(a.byID))
	for _, r := range a.byID {
		out = append(out, r)
	}
	a.byID = nil
	return out
}

func (a *adoptedRuns) ids() (runs, sessions []string) {
	a.mu.Lock()
	defer a.mu.Unlock()
	for id, r := range a.byID {
		runs = append(runs, id)
		if r.session.ID != "" {
			sessions = append(sessions, r.session.ID)
		}
	}
	return runs, sessions
}

func (a *adoptedRuns) setRelease(sessionID string, release func()) {
	if release == nil {
		return // the session has no stored grants: keep the no-op
	}
	a.mu.Lock()
	defer a.mu.Unlock()
	for _, r := range a.byID {
		if r.session.ID == sessionID {
			r.release = release
		}
	}
}

func (b *TaskBoard) adoptedSessions() []string {
	_, sessions := b.adopted.ids()
	return sessions
}

func (b *TaskBoard) setAdoptedRelease(sessionID string, release func()) {
	b.adopted.setRelease(sessionID, release)
}

// ReattachRuns adopts the headless runs the runner kept alive through the last quit: Recover then
// leaves them running and follows them to their end. A run whose runner lost the session is not
// adopted and settles as stuck. Run it before RestoreRunnerGrants and Recover.
func (b *TaskBoard) ReattachRuns(ctx context.Context) {
	host := b.deps.AgentRunner
	if host == nil {
		return
	}
	// A host that cannot be asked leaves the others' runs adopted.
	held, err := host.HeldRuns(ctx)
	if err != nil {
		slog.Warn("ade: held runs", "scope", "ade", "err", err)
	}
	for _, id := range held {
		if strings.HasPrefix(id, setupPrefix) {
			if !b.adoptSetup(id) {
				host.DropRun(ctx, id)
			}
			continue
		}
		run, err := b.deps.Tasks.GetRun(id)
		if errors.Is(err, repos.ErrRunNotFound) {
			// No run row: a run deleted since. Nothing follows it.
			host.DropRun(ctx, id)
			continue
		}
		if err != nil {
			slog.Warn("ade: reattach run", "scope", "ade", "run", id, "err", err)
			continue
		}
		ad, ok := b.adoptable(run)
		if !ok {
			host.DropRun(ctx, id)
			continue
		}
		b.adopted.add(ad)
	}
}

// adoptable resolves what following run needs: its row is running, its session row and provider
// exist and the provider reads its output back.
func (b *TaskBoard) adoptable(run model.AdeRun) (*adoptedRun, bool) {
	if run.State != model.AdeRunRunning || run.Purpose != "" {
		return nil, false
	}
	if run.SessionID == "" {
		// Only a script step starts a sessionless run session.
		return &adoptedRun{run: run, script: true, release: func() {}}, true
	}
	sess, err := b.deps.Sessions.Get(run.SessionID)
	if err != nil || sess == nil || sess.State != model.AdeSessionStateRunning {
		return nil, false
	}
	agent, err := b.agentFor(sess.Provider)
	if err != nil {
		return nil, false
	}
	if _, ok := harness.HeadlessOf(agent); !ok {
		return nil, false
	}
	if _, ok := harness.StreamerOf(agent); !ok {
		return nil, false
	}
	return &adoptedRun{run: run, session: *sess, agent: agent, release: func() {}}, true
}

// startAdopted follows each adopted run in the background; Close waits for them.
func (b *TaskBoard) startAdopted() {
	b.startAdoptedSetups()
	for _, ad := range b.adopted.take() {
		if !b.track() {
			return
		}
		ctx, endRun := b.beginLive(b.live, ad.run.ID)
		go func() {
			defer b.untrack()
			defer endRun()
			if ad.script {
				b.superviseAdoptedScript(ctx, ad)
				return
			}
			b.superviseAdopted(ctx, ad)
		}()
	}
}

// superviseAdopted is superviseAgent for a run an earlier process started: it reads the child's
// journal from the last applied record, then records the outcome as a live run would.
func (b *TaskBoard) superviseAdopted(ctx context.Context, ad *adoptedRun) {
	run, sess := ad.run, ad.session
	headless, _ := harness.HeadlessOf(ad.agent)
	streamer, _ := harness.StreamerOf(ad.agent)
	l := agentLaunch{def: b.adoptedStep(run), sessionID: sess.ID, resume: sess.Resumes, agent: ad.agent}
	sink := b.newLogSink(repos.AdeLogRun, run.ID, run.TaskID)
	// The settings were released at the quit; resolving them again gives the mask back.
	prep, err := b.headlessApp(ctx, l, run.ID, run.TaskID, true)
	if err != nil {
		slog.Warn("ade: reattach run settings", "scope", "ade", "run", run.ID, "err", err)
	}
	defer prep.Release()
	sink.setMask(secrets.NewMasker(prep.Secrets...))
	onLimits := b.deps.OnRateLimits
	if !harness.ReportsUsage(ad.agent) {
		onLimits = nil
	}
	stdout, stderr := streamer.Streams(harness.Handler{
		OnLine:       func(l harness.Line) { sink.add(l.Stream, l.Text) },
		OnRateLimits: onLimits,
		OnSessionID:  func(id string) { b.learnAgentSessionID(sess.ID, id, nil) },
	})
	ex, err := b.deps.AgentRunner.NewRun(run.ID, b.detachRun).Follow(ctx, procgroup.Opts{
		Stdout: stdout, Stderr: stderr, Timeout: b.adoptedTimeout(run, l.def),
	})
	stdout.Flush()
	stderr.Flush()
	exit := harness.Exit{Code: ex.Code, TimedOut: ex.TimedOut, Cancelled: ex.Cancelled}
	complete := func(out outcome) {
		if err == nil && !exit.TimedOut {
			out = resumable(sess, out)
		}
		b.completeRun(run, sess.ID, out)
	}
	e := runEnd{exit: exit, err: err, sink: sink, complete: complete, headless: headless}
	b.settleAgent(ctx, run, l, e, func() { ad.release(); b.removeRunFiles(run.ID) })
}

// resumable lets a run that ended with no finish_step report continue its conversation: a
// finish_step during the quit never reached this process.
func resumable(sess model.AdeSession, out outcome) outcome {
	if out.state == model.AdeRunFailed && !out.lost && out.out.Source != runoutcome.SourceAgent && !out.noAdvance {
		stuck := fromOutcome(model.AdeRunStuck, restartOutcome.Outcome)
		stuck.exit, stuck.resumeID = out.exit, sess.AgentSessionID
		return stuck
	}
	return out
}

// adoptedStep is the workflow step an adopted run belongs to; zero if it left the workflow.
func (b *TaskBoard) adoptedStep(run model.AdeRun) stepDef {
	tc, err := b.loadTaskCtx(run.TaskID)
	if err != nil {
		return stepDef{}
	}
	return tuiStepDef(tc, run.StepID)
}

// adoptedTimeout is what is left of the step's limit; a run past it times out at once.
func (b *TaskBoard) adoptedTimeout(run model.AdeRun, def stepDef) time.Duration {
	left := parseStepTimeout(def.Timeout)
	if run.StartedAt != nil {
		left -= b.deps.Now().Sub(time.UnixMilli(*run.StartedAt))
	}
	return max(left, time.Millisecond)
}

// removeRunFiles deletes the MCP config and app settings files a run's launch wrote.
func (b *TaskBoard) removeRunFiles(runID string) {
	if b.deps.AgentDir == "" {
		return
	}
	files, _ := fileservice.Host().Glob(filepath.Join(b.deps.AgentDir, runID+"-*"))
	for _, f := range files {
		if err := fileservice.Host().Remove(f); err != nil && !os.IsNotExist(err) {
			slog.Warn("ade: remove run file", "scope", "ade", "file", f, "err", err)
		}
	}
}
