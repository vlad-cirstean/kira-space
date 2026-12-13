package agentrunner

import (
	"bytes"
	"cmp"
	"context"
	"errors"
	"fmt"
	"io"
	"slices"
	"sync"
	"syscall"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/procgroup"
	"github.com/kirathecat/kira-studio/internal/runner/client"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
)

const (
	// defaultGrace is SIGTERM's window before SIGKILL when the caller names none.
	defaultGrace = 2 * time.Second
	// killWait bounds the wait for a SIGKILLed child's exit record.
	killWait = 5 * time.Second
)

// NewRun is the runner session of one headless run, keyed by its run id. detach, when it reports
// true for a cancelled context, leaves the child running (a quit) instead of stopping it.
func (h *Host) NewRun(runID string, detach func(context.Context) bool) harness.Reattachable {
	return h.newRun(proto.TagRun, runID, detach, nil)
}

// NewRunGap is NewRun for a run whose output is stored: onGap runs once when the runner lost
// output the run had not read.
func (h *Host) NewRunGap(runID string, detach func(context.Context) bool, onGap func()) harness.Reattachable {
	return h.newRun(proto.TagRun, runID, detach, onGap)
}

// NewScriptRun is the runner session of one background script run (headless or smart), keyed by
// its run id and tagged as a script so the ADE run reattach never sees it.
func (h *Host) NewScriptRun(runID string, detach func(context.Context) bool, onGap func()) harness.Reattachable {
	return h.newRun(proto.TagScript, runID, detach, onGap)
}

func (h *Host) newRun(tag string, runID string, detach func(context.Context) bool, onGap func()) *Run {
	return &Run{h: h, id: runID, tag: tag, detach: detach, onGap: onGap}
}

// Run is one headless run on the runner. It implements harness.Reattachable.
type Run struct {
	h      *Host
	id     string
	tag    string
	detach func(context.Context) bool
	onGap  func()
}

// signalCode is the exit code of a child that a signal ended.
const signalCode = -1

// Run starts argv as a pipe session (stdin is the prompt) and follows it to its end.
func (r *Run) Run(ctx context.Context, argv []string, o procgroup.Opts) (procgroup.Exit, error) {
	var prompt []byte
	if o.Stdin != nil {
		var err error
		if prompt, err = io.ReadAll(o.Stdin); err != nil {
			return procgroup.Exit{}, fmt.Errorf("agent runner: read prompt: %w", err)
		}
	}
	h := r.h
	row := repos.RunnerSession{SessionID: r.id, HostID: h.ID(), RunnerVer: h.cfg.Version, Kind: proto.ModePipe, Owner: r.id}
	if err := h.cfg.Store.Put(row); err != nil {
		return procgroup.Exit{}, fmt.Errorf("agent runner: %w", err)
	}
	sctx, cancel := context.WithTimeout(ctx, rpcTimeout)
	spec := proto.SpawnSpec{Session: r.id, Mode: proto.ModePipe, Argv: argv, Env: o.Env, Dir: o.Dir, Stdin: prompt, CloseStdin: true, Tag: proto.Tag{Kind: r.tag, Owner: r.id}}
	if rm := h.remote(); rm != nil {
		// The command line names this machine's shell and the env its own variables: the host runs
		// its own shell, and the caller's variables (the run's own, never this machine's whole
		// environment) add to the host's base.
		spec.Argv, spec.Env, spec.AddEnv = append([]string{cmpShell(rm.Shell)}, argv[1:]...), nil, o.Env
		// The script's last word names files of this machine (MCP configs, app settings, context):
		// copy them into the host and name the copies.
		if rm.Ship != nil && len(spec.Argv) > 1 {
			last := len(spec.Argv) - 1
			shipped, err := rm.Ship(sctx, r.id, spec.Argv[last])
			if err != nil {
				cancel()
				_ = h.cfg.Store.Delete(r.id)
				h.unship(r.id)
				return procgroup.Exit{}, fmt.Errorf("agent runner: host %s: %w", rm.ID, err)
			}
			spec.Argv[last] = shipped
		}
	}
	sp, err := h.cl.Start(sctx, spec)
	cancel()
	if err != nil {
		_ = h.cfg.Store.Delete(r.id)
		h.unship(r.id)
		if errors.Is(err, client.ErrClosed) {
			return procgroup.Exit{}, harness.ErrDetached // the host stopped before the child began; same as a link lost after
		}
		return procgroup.Exit{}, fmt.Errorf("agent runner: start: %w", err)
	}
	if o.OnStart != nil {
		if done := o.OnStart(sp.Pid); done != nil {
			defer done()
		}
	}
	return r.follow(ctx, h.cl, o)
}

// Follow joins the session an earlier life started. o.Timeout is what is left of the run's limit.
func (r *Run) Follow(ctx context.Context, o procgroup.Opts) (procgroup.Exit, error) {
	rows, err := r.h.cfg.Store.ListByHost(r.h.ID())
	if err != nil {
		return procgroup.Exit{}, err
	}
	i := slices.IndexFunc(rows, func(s repos.RunnerSession) bool { return s.SessionID == r.id })
	if i < 0 {
		return procgroup.Exit{}, ErrGone
	}
	cl, err := r.h.clientFor(rows[i].RunnerVer)
	if err != nil {
		return procgroup.Exit{}, err
	}
	return r.follow(ctx, cl, o)
}

func (r *Run) follow(ctx context.Context, cl *client.Client, o procgroup.Opts) (procgroup.Exit, error) {
	r.h.hold(r.id, proto.Tag{Kind: r.tag, Owner: r.id})
	defer r.h.unhold(r.id)
	feed := &lineFeed{out: o.Stdout, err: o.Stderr}
	var h client.Handler = feed
	if r.onGap != nil {
		last, err := r.h.cfg.Store.LastSeq(r.id)
		if err != nil {
			return procgroup.Exit{}, fmt.Errorf("agent runner: %w", err)
		}
		h = &gapFeed{Handler: feed, next: last + 1, onGap: r.onGap}
	}
	ss, err := cl.Open(r.id, h)
	if err != nil {
		if errors.Is(err, client.ErrClosed) {
			return procgroup.Exit{}, harness.ErrDetached
		}
		return procgroup.Exit{}, fmt.Errorf("agent runner: attach: %w", err)
	}
	grace := o.Grace
	if grace <= 0 {
		grace = defaultGrace
	}
	timer := time.NewTimer(o.Timeout)
	defer timer.Stop()
	var ex procgroup.Exit
	exitedFirst := false
	select {
	case <-ss.Done():
		exitedFirst = true
	case <-timer.C:
		ex.TimedOut = true
	case <-ctx.Done():
		if r.detach != nil && r.detach(ctx) {
			ss.Close()
			return procgroup.Exit{}, harness.ErrDetached
		}
		ex.Cancelled = true
	}
	if ex.TimedOut || ex.Cancelled {
		if !stop(ss, grace) {
			ss.Close()
			return procgroup.Exit{}, fmt.Errorf("agent runner: run %s did not stop", r.id)
		}
	}
	exit, err := r.settle(ss, feed, ex)
	// The select picks at random when ctx ended and the exit record landed together: a signal death
	// after the cancel is still a cancel, as procgroup.RunSession reports it.
	if err == nil && exitedFirst && exit.Code == signalCode && ctx.Err() != nil {
		exit.Cancelled = true
	}
	return exit, err
}

// stop hangs the child up, then kills it; false when no exit record came.
func stop(ss *client.Session, grace time.Duration) bool {
	_ = ss.Signal(int(syscall.SIGTERM))
	if waitDone(ss, grace) {
		return true
	}
	_ = ss.Signal(int(syscall.SIGKILL))
	return waitDone(ss, killWait)
}

func waitDone(ss *client.Session, d time.Duration) bool {
	t := time.NewTimer(d)
	defer t.Stop()
	select {
	case <-ss.Done():
		return true
	case <-t.C:
		return false
	}
}

// settle turns the ended session into the run's exit: an exit record is the child's, a closed
// client is a detach, anything else an error.
func (r *Run) settle(ss *client.Session, feed *lineFeed, ex procgroup.Exit) (procgroup.Exit, error) {
	<-ss.Done()
	err := ss.Err()
	exit := feed.exitRecord()
	switch {
	case err == nil && exit != nil && !exit.Lost:
		r.release(ss)
		ex.Code = exit.Code
		if exit.Signal != 0 {
			ex.Code = signalCode
		}
		return ex, nil
	case errors.Is(err, client.ErrClosed):
		return procgroup.Exit{}, harness.ErrDetached
	}
	var pe *proto.Error
	if errors.As(err, &pe) {
		_ = r.h.cfg.Store.Delete(r.id) // the runner no longer has it
	}
	if err == nil {
		err = errors.New("the runner lost the child's exit")
	}
	return procgroup.Exit{}, fmt.Errorf("agent runner: run %s: %w", r.id, err)
}

// release forgets an exited session on the runner and drops its row.
func (r *Run) release(ss *client.Session) {
	ctx, cancel := context.WithTimeout(context.Background(), rpcTimeout)
	defer cancel()
	if err := ss.Forget(ctx); err != nil {
		r.h.cfg.Log.Warn("agent runner: forget run", "scope", "ade", "run", r.id, "err", err)
	}
	if err := r.h.cfg.Store.Delete(r.id); err != nil {
		r.h.cfg.Log.Warn("agent runner: delete run row", "scope", "ade", "run", r.id, "err", err)
	}
	r.h.unship(r.id)
}

// lineFeed is the client Handler of a pipe session: line records become whole lines on the
// writers, a long line's chunks joined first.
type lineFeed struct {
	out, err io.Writer

	mu   sync.Mutex
	part map[uint8][]byte
	exit *proto.ExitPayload
}

func (f *lineFeed) Apply(r *proto.Record) error {
	switch journalKind(r.Kind) {
	case kindLine:
		var lp proto.LinePayload
		if err := proto.Decode(r.Payload, &lp); err != nil {
			return err
		}
		return f.line(lp)
	case kindExit:
		var e proto.ExitPayload
		if err := proto.Decode(r.Payload, &e); err != nil {
			return err
		}
		f.mu.Lock()
		f.exit = &e
		f.mu.Unlock()
	}
	return nil
}

func (f *lineFeed) line(lp proto.LinePayload) error {
	f.mu.Lock()
	defer f.mu.Unlock()
	if f.part == nil {
		f.part = map[uint8][]byte{}
	}
	text := slices.Concat(f.part[lp.Stream], lp.Text)
	if lp.Partial {
		f.part[lp.Stream] = text
		return nil
	}
	delete(f.part, lp.Stream)
	w := f.out
	if lp.Stream == proto.StreamStderr {
		w = f.err
	}
	if w == nil {
		return nil
	}
	_, err := w.Write(append(bytes.Clone(text), '\n'))
	return err
}

func (f *lineFeed) exitRecord() *proto.ExitPayload {
	f.mu.Lock()
	defer f.mu.Unlock()
	return f.exit
}

// gapFeed reports once when the records a run reads skip any: output the runner dropped while this
// process was away, or a gap record the journal itself wrote.
type gapFeed struct {
	client.Handler
	next  uint64
	onGap func()
	done  bool
}

func (g *gapFeed) Apply(r *proto.Record) error {
	if !g.done && (r.Seq > g.next || journalKind(r.Kind) == kindGap) {
		g.done = true
		g.onGap()
	}
	g.next = r.Seq + 1
	return g.Handler.Apply(r)
}

// HeldRuns lists the ADE runs whose session the runner still holds. A row whose session or
// daemon is gone is dropped: that run settles as it does without a runner.
func (h *Host) HeldRuns(ctx context.Context) ([]string, error) { return h.heldPipe(ctx, proto.TagRun) }

// HeldScripts is HeldRuns for background script runs.
func (h *Host) HeldScripts(ctx context.Context) ([]string, error) {
	return h.heldPipe(ctx, proto.TagScript)
}

func (h *Host) heldPipe(ctx context.Context, kind string) ([]string, error) {
	rows, err := h.cfg.Store.ListByHost(h.ID())
	if err != nil {
		return nil, err
	}
	live := map[string]map[string]string{} // by runner version; nil: its daemon is gone
	var held []string
	for _, row := range rows {
		if row.Kind != proto.ModePipe {
			continue
		}
		sessions, seen := live[row.RunnerVer]
		if !seen {
			if sessions, err = h.sessionsOf(ctx, row.RunnerVer); err != nil {
				return nil, err
			}
			live[row.RunnerVer] = sessions
		}
		got, ok := sessions[row.SessionID]
		switch {
		case !ok:
			_ = h.cfg.Store.Delete(row.SessionID)
		case got == kind:
			held = append(held, row.SessionID)
		}
	}
	return held, nil
}

// sessionsOf is the ids the daemon of ver holds with their tag kind; nil when no daemon of that
// version runs. A daemon that tags nothing held only ADE runs and setups as pipe sessions.
func (h *Host) sessionsOf(ctx context.Context, ver string) (map[string]string, error) {
	cl, err := h.clientFor(ver)
	if errors.Is(err, ErrGone) {
		return nil, nil
	}
	if err != nil {
		return nil, err
	}
	ctx, cancel := context.WithTimeout(ctx, rpcTimeout)
	defer cancel()
	list, err := cl.List(ctx)
	if err != nil {
		return nil, fmt.Errorf("agent runner: list: %w", err)
	}
	ids := make(map[string]string, len(list))
	for _, s := range list {
		ids[s.Session] = cmp.Or(s.Tag.Kind, proto.TagRun)
	}
	return ids, nil
}

// DropRun forgets a run's session and row: nothing follows it any more.
func (h *Host) DropRun(ctx context.Context, runID string) {
	rows, err := h.cfg.Store.ListByHost(h.ID())
	if err == nil {
		if i := slices.IndexFunc(rows, func(s repos.RunnerSession) bool { return s.SessionID == runID }); i >= 0 {
			if cl, cerr := h.clientFor(rows[i].RunnerVer); cerr == nil {
				ctx, cancel := context.WithTimeout(ctx, rpcTimeout)
				_ = cl.Forget(ctx, runID)
				cancel()
			}
		}
	}
	if err := h.cfg.Store.Delete(runID); err != nil {
		h.cfg.Log.Warn("agent runner: drop run row", "scope", "ade", "run", runID, "err", err)
	}
	h.unship(runID)
}
