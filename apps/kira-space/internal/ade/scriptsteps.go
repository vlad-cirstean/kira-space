package ade

import (
	"context"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitprepare"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/linewriter"
	"github.com/kirathecat/kira-studio/internal/procgroup"
)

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

// stepRunner is where a script step's child runs: the runner, so the step survives an update, or
// this process when the step cannot be followed later (test seam, no local runner, sandbox, host
// task).
func (b *TaskBoard) stepRunner(ctx context.Context, run model.AdeRun, sbx *sandboxRun, sink *logSink) gitprepare.Runner {
	d := b.deps
	if d.Scripts != nil || d.AgentRunner == nil || sbx.on() || !d.AgentRunner.LocalUp(ctx) {
		return b.scriptRunner()
	}
	if host, err := b.hostOfTask(run.TaskID); host != "" || err != nil {
		return b.scriptRunner()
	}
	return gitprepare.NewLaunchRunner(func(ctx context.Context, argv []string, o procgroup.Opts) (procgroup.Exit, error) {
		return d.AgentRunner.NewRunGap(run.ID, b.detachRun, sink.gap).Run(ctx, argv, o)
	})
}

// superviseAdoptedScript follows a script step an earlier process started and settles it as a live
// one would. Its output is unmasked, as a live step's is.
func (b *TaskBoard) superviseAdoptedScript(ctx context.Context, ad *adoptedRun) {
	run := ad.run
	def := b.adoptedStep(run)
	sink := b.newLogSink(repos.AdeLogRun, run.ID, run.TaskID)
	res, err := b.followStored(ctx, run.ID, sink, b.adoptedTimeout(run, def))
	b.settleScript(ctx, run, def, res, err, sink, nil)
}
