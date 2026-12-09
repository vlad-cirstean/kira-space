package hostgit

import (
	"context"
	"errors"
	"fmt"
	"io"
	"path"
	"strings"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/runner/pack"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
)

// Op states the desktop records. Blocked is any op that ended non-zero: it needs the user, and
// Reason says why.
const (
	OpRunning = "running"
	OpDone    = "done"
	OpBlocked = "blocked"
)

// OpRecord is what the desktop keeps of one routed op of a host: a host_git_ops row.
type OpRecord = repos.HostGitOp

// OpStore persists OpRecords, one row per host, runner version and op id.
type OpStore interface {
	Put(OpRecord) error
}

// Ops answers the routed ops (`kira-git push|pull|fetch`) a host's runner sends to this desktop.
// It moves objects between the host repo and a mirror over pack streams and talks to origin from
// the mirror, with credentials that never leave the desktop.
type Ops struct {
	HostID string
	// RunnerVer is the version of the host's runner; its op ids restart with each version.
	RunnerVer func() string
	Mirrors   *Mirrors
	Bridge    *Bridge
	Link      Link
	Kira      string // the executable that answers `gitbridge`
	// Sources maps a repository id to the user's clone on this machine; its origin is the remote.
	Sources func(repoID string) (string, error)
	// OwnsBranch reports whether a task placed on this host owns branch of repoID. A routed push
	// ships only such branches; nil refuses every push.
	OwnsBranch func(repoID, branch string) (bool, error)
	// Creds runs fn with the environment git needs to log in to origin (the askpass broker's
	// per-op env). Nil runs fn with no credential help.
	Creds   func(ctx context.Context, fn func(env []string) error) error
	Store   OpStore
	OnError func(error) // store failures; the op itself goes on
	Now     func() time.Time
}

func (o *Ops) now() time.Time {
	if o.Now != nil {
		return o.Now()
	}
	return time.Now()
}

func (o *Ops) runnerVer() string {
	if o.RunnerVer == nil {
		return ""
	}
	return o.RunnerVer()
}

func (o *Ops) put(r OpRecord) {
	if o.Store == nil {
		return
	}
	if err := o.Store.Put(r); err != nil && o.OnError != nil {
		o.OnError(err)
	}
}

// ServePeer is client.Options.OnPeerStream's answer to a RoutedOp. Other messages are ignored.
func (o *Ops) ServePeer(ctx context.Context, first proto.Message, st pack.HalfCloser) {
	op, ok := first.(*proto.RoutedOp)
	if !ok {
		return
	}
	// The runner sends nothing after the op: a read that ends means it closed the stream (its
	// timeout passed or the link broke), so the op, credential prompt included, stops too.
	ctx, stop := context.WithCancel(ctx)
	defer stop()
	go func() { _, _ = io.Copy(io.Discard, st); stop() }()
	rec := OpRecord{
		HostID: o.HostID, RunnerVer: o.runnerVer(), OpID: op.ID, Op: op.Op, RepoID: op.Repo, Branch: op.Branch,
		State: OpRunning, Replayed: op.Replayed, CreatedMs: op.QueuedMs,
	}
	if rec.CreatedMs == 0 {
		rec.CreatedMs = o.now().UnixMilli()
	}
	o.put(rec)
	say := func(format string, a ...any) {
		for _, l := range strings.Split(strings.TrimRight(fmt.Sprintf(format, a...), "\n"), "\n") {
			_ = proto.WriteFrame(st, &proto.OpStep{Line: l})
		}
	}
	err := o.run(ctx, op, say)
	code := 0
	rec.State = OpDone
	if err != nil {
		code, rec.State, rec.Reason = 1, OpBlocked, reason(err)
		say("%s", rec.Reason)
	}
	rec.DoneMs = o.now().UnixMilli()
	o.put(rec)
	_ = proto.WriteFrame(st, &proto.OpDone{ID: op.ID, Code: code})
}

// PeerHandler serves both kinds of stream a host's runner opens: reverse pack streams and routed
// ops. It is client.Options.OnPeerStream for a Conn to the host.
func PeerHandler(m *Mirrors, o *Ops) func(ctx context.Context, first proto.Message, st pack.HalfCloser) {
	return func(ctx context.Context, first proto.Message, st pack.HalfCloser) {
		if _, ok := first.(*proto.RoutedOp); ok {
			o.ServePeer(ctx, first, st)
			return
		}
		m.ServePeer(ctx, first, st)
	}
}

// reason is git's own message when git failed, else the error text.
func reason(err error) string {
	var ge *Error
	if errors.As(err, &ge) {
		if s := strings.TrimSpace(ge.Stderr); s != "" {
			return s
		}
	}
	return err.Error()
}

func short(sha string) string {
	sha = strings.TrimSpace(sha)
	return sha[:min(12, len(sha))]
}

func (o *Ops) run(ctx context.Context, op *proto.RoutedOp, say func(string, ...any)) error {
	if err := o.check(ctx, op); err != nil {
		return err
	}
	if _, err := o.Mirrors.Existing(op.Repo); err != nil {
		return err
	}
	source, err := o.Sources(op.Repo)
	if err != nil {
		return err
	}
	origin, err := o.Mirrors.Git.Run(ctx, source, nil, "remote", "get-url", "origin")
	if err != nil {
		return fmt.Errorf("repository %s has no origin: %w", op.Repo, err)
	}
	origin = strings.TrimSpace(origin)
	switch op.Op {
	case proto.OpPush:
		if err := o.checkPush(ctx, op, source); err != nil {
			return err
		}
		return o.push(ctx, op, origin, say)
	case proto.OpPull, proto.OpFetch:
		return o.pull(ctx, op, origin, say)
	}
	return fmt.Errorf("unknown op %q", op.Op)
}

func (o *Ops) check(ctx context.Context, op *proto.RoutedOp) error {
	if err := checkID("repo", op.Repo); err != nil {
		return err
	}
	for _, p := range []string{op.GitDir, op.Dir, op.Runner} {
		if !path.IsAbs(p) || strings.ContainsAny(p, " \t\r\n%") {
			return fmt.Errorf("hostgit: %q must be an absolute path without spaces", p)
		}
	}
	if op.Branch != "" {
		return o.Mirrors.CheckBranch(ctx, op.Branch)
	}
	return nil
}

func (o *Ops) withCreds(ctx context.Context, fn func(env []string) error) error {
	env := []string{"GIT_TERMINAL_PROMPT=0"}
	if o.Creds == nil {
		return fn(env)
	}
	return o.Creds(ctx, func(opEnv []string) error { return fn(append(env, opEnv...)) })
}

// checkPush refuses a push that is not the host task's own branch: the user's credentials must not
// carry whatever branch an agent names, the repository's default branch least of all.
func (o *Ops) checkPush(ctx context.Context, op *proto.RoutedOp, source string) error {
	if op.Branch == "" {
		return errors.New("push needs a branch")
	}
	if o.OwnsBranch == nil {
		return fmt.Errorf("push %s: not allowed from this host", op.Branch)
	}
	owned, err := o.OwnsBranch(op.Repo, op.Branch)
	if err != nil {
		return err
	}
	if !owned {
		return fmt.Errorf("push %s: not a branch of a task in this host", op.Branch)
	}
	head, err := o.Mirrors.Git.Run(ctx, source, nil, "symbolic-ref", "--short", "-q", "refs/remotes/origin/HEAD")
	if err == nil && strings.TrimPrefix(strings.TrimSpace(head), "origin/") == op.Branch {
		return fmt.Errorf("push %s: the default branch is not pushed from a host", op.Branch)
	}
	return nil
}

func (o *Ops) push(ctx context.Context, op *proto.RoutedOp, origin string, say func(string, ...any)) error {
	ref := "refs/heads/" + op.Branch
	say("mirror fetch: %s from the host", op.Branch)
	if err := o.Mirrors.FetchHost(ctx, o.Bridge, o.Kira, o.HostID, op.Repo, op.GitDir, "+"+ref+":"+ref); err != nil {
		return fmt.Errorf("mirror fetch: %w", err)
	}
	mirror, err := o.Mirrors.Path(op.Repo)
	if err != nil {
		return err
	}
	tip, err := o.Mirrors.Git.Run(ctx, mirror, nil, "rev-parse", ref)
	if err != nil {
		return err
	}
	say("mirror fetch: %s at %s", op.Branch, short(tip))
	var out, errOut string
	err = o.withCreds(ctx, func(env []string) (perr error) {
		out, errOut, perr = o.Mirrors.Git.RunAll(ctx, mirror, env, "push", "--porcelain", origin, ref+":"+ref)
		return perr
	})
	if err != nil {
		return fmt.Errorf("push origin %s: %w", op.Branch, err)
	}
	for _, l := range strings.Split(errOut, "\n") {
		if strings.HasPrefix(l, "remote:") {
			say("%s", l)
		}
	}
	say("push origin %s: ok (%s)", op.Branch, pushSummary(out))
	return nil
}

// pushSummary is the third column of git push --porcelain's ref line: `a1b2c3d..e4f5g6h`,
// `[new branch]` or `[up to date]`.
func pushSummary(porcelain string) string {
	for _, l := range strings.Split(porcelain, "\n") {
		if f := strings.Split(l, "\t"); len(f) >= 3 {
			return strings.TrimSpace(f[2])
		}
	}
	return "done"
}

func (o *Ops) pull(ctx context.Context, op *proto.RoutedOp, origin string, say func(string, ...any)) error {
	spec, hostSpec := "+refs/heads/*:refs/remotes/origin/*", "+refs/remotes/origin/*:refs/remotes/origin/*"
	if op.Branch != "" {
		b := op.Branch
		spec = "+refs/heads/" + b + ":refs/remotes/origin/" + b
		hostSpec = "+refs/remotes/origin/" + b + ":refs/remotes/origin/" + b
	}
	mirror, err := o.Mirrors.Existing(op.Repo)
	if err != nil {
		return err
	}
	say("origin fetch: %s", strings.TrimPrefix(spec, "+"))
	err = o.withCreds(ctx, func(env []string) error {
		_, e := o.Mirrors.Git.Run(ctx, mirror, env, "fetch", "-q", "--no-tags", origin, spec)
		return e
	})
	if err != nil {
		return fmt.Errorf("origin fetch: %w", err)
	}
	x := Exec{Link: o.Link, HostID: o.HostID}
	say("host fetch: from the mirror over a pack stream")
	_, err = x.Run(ctx, op.GitDir, "-c", "protocol.ext.allow=always", "fetch", "-q", "--no-tags",
		fmt.Sprintf("ext::%s pack-bridge %%S desktop:%s", op.Runner, op.Repo), hostSpec)
	if err != nil {
		return fmt.Errorf("host fetch: %w", err)
	}
	if op.Op == proto.OpFetch {
		say("fetch origin: ok")
		return nil
	}
	remote := "refs/remotes/origin/" + op.Branch
	tip, err := x.Run(ctx, op.GitDir, "rev-parse", remote)
	if err != nil {
		return fmt.Errorf("origin has no branch %s", op.Branch)
	}
	if _, err := x.Run(ctx, op.Dir, "merge", "--ff-only", remote); err != nil {
		return fmt.Errorf("pull %s: %w", op.Branch, err)
	}
	say("pull %s: ok (origin at %s)", op.Branch, short(tip))
	return nil
}
