package ade

import (
	"context"
	"log/slog"
	"slices"
	"strings"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitprepare"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/linewriter"
	"github.com/kirathecat/kira-studio/internal/procgroup"
	"github.com/kirathecat/kira-studio/internal/secrets"
)

// setupPrefix names a prepare script's runner session: setup-<branch id>.
const setupPrefix = "setup-"

func setupOwner(branchID string) string { return setupPrefix + branchID }

// adoptedSetup is a prepare script the runner kept through the last quit.
type adoptedSetup struct {
	branch model.AdeTaskBranch
	setup  model.AdeWorktreeSetup
}

type adoptedSetups struct {
	mu     sync.Mutex
	setups map[string]*adoptedSetup // by branch id
	// setupSeen outlives takeSetups: the mask prune reads it after the setups are followed.
	setupSeen []string
}

func (a *adoptedSetups) addSetup(s *adoptedSetup) {
	a.mu.Lock()
	defer a.mu.Unlock()
	if a.setups == nil {
		a.setups = map[string]*adoptedSetup{}
	}
	a.setups[s.branch.ID] = s
	a.setupSeen = append(a.setupSeen, s.branch.ID)
}

// takeSetups empties the setup set.
func (a *adoptedSetups) takeSetups() []*adoptedSetup {
	a.mu.Lock()
	defer a.mu.Unlock()
	out := make([]*adoptedSetup, 0, len(a.setups))
	for _, s := range a.setups {
		out = append(out, s)
	}
	a.setups = nil
	return out
}

func (a *adoptedSetups) seenSetups() []string {
	a.mu.Lock()
	defer a.mu.Unlock()
	return slices.Clone(a.setupSeen)
}

func (a *adoptedSetups) setupBranchIDs() []string {
	a.mu.Lock()
	defer a.mu.Unlock()
	ids := make([]string, 0, len(a.setups))
	for id := range a.setups {
		ids = append(ids, id)
	}
	return ids
}

// detachRun says a cancelled run context is the app quitting, not a stop: the child lives on.
func (b *TaskBoard) detachRun(ctx context.Context) bool {
	cause := context.Cause(ctx)
	return b.ctx.Err() != nil && cause != errStopped && cause != errArchived
}

// ReattachRuns adopts the prepare scripts the runner kept alive through the last quit: Recover then
// leaves them running and follows them to their end. Run it before Recover.
func (b *TaskBoard) ReattachRuns(ctx context.Context) {
	host := b.deps.AgentRunner
	if host == nil {
		return
	}
	// A host that cannot be asked leaves the others' sessions adopted.
	held, err := host.HeldRuns(ctx)
	if err != nil {
		slog.Warn("ade: held runs", "scope", "ade", "err", err)
	}
	for _, id := range held {
		if !strings.HasPrefix(id, setupPrefix) || !b.adoptSetup(id) {
			host.DropRun(ctx, id)
		}
	}
}

// startAdopted follows each adopted prepare script in the background; Close waits for them.
func (b *TaskBoard) startAdopted() { b.startAdoptedSetups() }

// setupRunner runs a Local task's prepare script as a runner session so it survives an update:
// its secret mask is sealed first, since the next process cannot rebuild it. ok is false for the
// in-process runner: the test seam, no runner, no sealing key or a runner that does not answer.
func (b *TaskBoard) setupRunner(ctx context.Context, sb model.AdeTaskBranch, script setupScript, sink *logSink) (gitprepare.Runner, bool) {
	d := b.deps
	if d.Scripts != nil || d.AgentRunner == nil || d.Masks == nil || !d.Masks.Status().Available {
		return nil, false
	}
	if !d.AgentRunner.LocalUp(ctx) {
		return nil, false
	}
	owner := setupOwner(sb.ID)
	if err := secrets.SealMask(d.Masks, owner, script.secretVals); err != nil {
		slog.Warn("ade: seal setup mask", "scope", "ade", "branch", sb.ID, "err", err)
		return nil, false
	}
	return gitprepare.NewLaunchRunner(func(ctx context.Context, argv []string, o procgroup.Opts) (procgroup.Exit, error) {
		return d.AgentRunner.NewRunGap(owner, b.detachRun, sink.gap).Run(ctx, argv, o)
	}), true
}

func (b *TaskBoard) dropSetupMask(branchID string) {
	if b.deps.Masks == nil {
		return
	}
	if err := secrets.DropMask(b.deps.Masks, setupOwner(branchID)); err != nil {
		slog.Warn("ade: drop setup mask", "scope", "ade", "branch", branchID, "err", err)
	}
}

// adoptSetup queues a held prepare session whose setup row still runs; false means nothing
// follows it.
func (b *TaskBoard) adoptSetup(runID string) bool {
	branchID := strings.TrimPrefix(runID, setupPrefix)
	su, err := b.deps.Tasks.GetSetup(branchID)
	if err != nil || su == nil || su.State != model.AdeSetupRunning {
		return false
	}
	sb, err := b.deps.Tasks.GetBranch(branchID)
	if err != nil {
		return false
	}
	b.adopted.addSetup(&adoptedSetup{branch: sb, setup: *su})
	return true
}

// AdoptedSetupMasks are the mask owners of the setups followed after this start; the rest of the
// sealed masks belong to runs that ended without the app.
func (b *TaskBoard) AdoptedSetupMasks() []string {
	ids := b.adopted.seenSetups()
	out := make([]string, len(ids))
	for i, id := range ids {
		out[i] = setupOwner(id)
	}
	return out
}

// startAdoptedSetups follows each adopted prepare script in the background.
func (b *TaskBoard) startAdoptedSetups() {
	for _, as := range b.adopted.takeSetups() {
		sctx, endSetup, ok := b.claimSetup(as.branch.ID)
		if !ok {
			continue
		}
		if !b.track() {
			endSetup()
			return
		}
		go func() {
			defer b.untrack()
			defer endSetup()
			b.superviseAdoptedSetup(sctx, as)
		}()
	}
}

// superviseAdoptedSetup follows a prepare script an earlier process started and settles it as a
// live one would.
func (b *TaskBoard) superviseAdoptedSetup(ctx context.Context, as *adoptedSetup) {
	sb, su := as.branch, as.setup
	sink := b.newLogSink(repos.AdeLogSetup, sb.ID, sb.TaskID)
	if mask, err := secrets.OpenMask(b.deps.Masks, setupOwner(sb.ID)); err != nil {
		sink.hide()
	} else {
		sink.setMask(mask)
	}
	op := b.startSessionOp(ctx, opSetup, sb.TaskID, "", "")
	op.SetCancel(func() bool { return b.cancelLive(b.setupLive, sb.ID, errStopped) != nil })
	timeout, timeoutText := b.adoptedSetupTimeout(sb, su)
	res, err := b.followStored(ctx, setupOwner(sb.ID), sink, timeout)
	b.settleSetup(ctx, sb, res, err, timeoutText, sink, op, su.StartedAt)
}

// adoptedSetupTimeout is what is left of the repo's prepare limit; a setup past it times out at
// once.
func (b *TaskBoard) adoptedSetupTimeout(sb model.AdeTaskBranch, su model.AdeWorktreeSetup) (time.Duration, string) {
	limit, text := gitprepare.DefaultPrepareTimeout, ""
	if rec, err := b.deps.CodeRepos.Get(sb.CodeRepoID); err == nil {
		if settings, err := b.deps.GitRepoSettings(rec.RepoID); err == nil {
			limit, text = gitsession.ParsePrepareTimeout(settings.WorktreePrepareTimeout)
		}
	}
	left := limit - b.deps.Now().Sub(time.UnixMilli(su.StartedAt))
	return max(left, time.Millisecond), text
}

// followStored joins the runner session owner and stores its output in sink from the last applied
// record; a gap adds one line. timeout is what is left of the run's limit.
func (b *TaskBoard) followStored(ctx context.Context, owner string, sink *logSink, timeout time.Duration) (gitprepare.Result, error) {
	stdout := linewriter.New(func(l string) { sink.add(logStdout, l) })
	stderr := linewriter.New(func(l string) { sink.add(logStderr, l) })
	exit, err := b.deps.AgentRunner.NewRunGap(owner, b.detachRun, sink.gap).Follow(ctx, procgroup.Opts{
		Stdout: stdout, Stderr: stderr, Timeout: timeout,
	})
	stdout.Flush()
	stderr.Flush()
	return gitprepare.Result{ExitCode: exit.Code, TimedOut: exit.TimedOut, Cancelled: exit.Cancelled}, err
}
