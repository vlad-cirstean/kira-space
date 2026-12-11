package ade

import (
	"context"
	"log/slog"
	"strings"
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

// setupRunner runs a Local task's prepare script as a runner session so it survives an update:
// its secret mask is sealed first, since the next process cannot rebuild it. ok is false for the
// in-process runner: the test seam, no runner, no sealing key or a runner that does not answer.
func (b *TaskBoard) setupRunner(ctx context.Context, sb model.AdeTaskBranch, script setupScript, sink *logSink) (gitprepare.Runner, bool) {
	d := b.deps
	if d.Scripts != nil || d.AgentRunner == nil || d.Masks == nil || !d.Masks.Status().Available {
		return nil, false
	}
	if _, err := d.AgentRunner.HeldRuns(ctx); err != nil {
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
	stdout := linewriter.New(func(l string) { sink.add(logStdout, l) })
	stderr := linewriter.New(func(l string) { sink.add(logStderr, l) })
	exit, err := b.deps.AgentRunner.NewRunGap(setupOwner(sb.ID), b.detachRun, sink.gap).Follow(ctx, procgroup.Opts{
		Stdout: stdout, Stderr: stderr, Timeout: timeout,
	})
	stdout.Flush()
	stderr.Flush()
	res := gitprepare.Result{ExitCode: exit.Code, TimedOut: exit.TimedOut, Cancelled: exit.Cancelled}
	b.settleSetup(ctx, sb, res, err, timeoutText, sink, op, su.StartedAt, b.onSetupReady)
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
