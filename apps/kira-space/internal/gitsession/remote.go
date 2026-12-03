package gitsession

import (
	"context"
	"fmt"
	"path/filepath"
	"strconv"
	"strings"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitaskpass"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitops"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitpreflight"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
)

// CancelRemote is remote.cancel's entry point. One remote op runs per repository across all connections;
// a second remote.run is refused, not queued (a push hidden behind a long fetch is worse, and cancel would be ambiguous).
func (e *RepoEntry) CancelRemote() bool {
	return e.remoteOp.tryCancel()
}

// RemoteOpParams holds remote.run's flat operation fields; gitrpc's wire type embeds it beside RepoID.
type RemoteOpParams struct {
	Kind        string `json:"kind"` // "fetch" | "push" | "pull" | "forcePush" | "deleteRemoteBranch"
	Remote      string `json:"remote"`
	Branch      string `json:"branch,omitempty"`
	SetUpstream bool   `json:"setUpstream,omitempty"`
	Prune       bool   `json:"prune,omitempty"`
	PruneTags   bool   `json:"pruneTags,omitempty"`
	Strategy    string `json:"strategy,omitempty"`
	// RebaseMerges (pull with strategy "rebase" only) comes from remote.pullPreflight
	// (gitpreflight.ResolveRebaseMerges) and is carried through unchanged.
	RebaseMerges      bool    `json:"rebaseMerges,omitempty"`
	ExpectedRemoteTip *string `json:"expectedRemoteTip,omitempty"`
	PlainForce        bool    `json:"plainForce,omitempty"`
	ConfirmToken      string  `json:"confirmToken,omitempty"`
	// RemoteBranch (sandbox MCP push) overrides the upstream-derived remote branch for push and forcePush.
	RemoteBranch string `json:"remoteBranch,omitempty"`
	// Refspecs (fetch only) replaces the whole-remote fetch with exactly these, no prune; in-process, not on the wire.
	Refspecs []string `json:"-"`
}

// RemoteOpError mirrors @kira/git-ipc's remote.run error shape.
type RemoteOpError struct {
	Kind    string `json:"kind"`
	Message string `json:"message"`
	// RemoteMessage is set only for a HookRejected: the hook's remote:-prefixed output, prefix stripped, right-trimmed.
	RemoteMessage *string `json:"remoteMessage,omitempty"`
}

// RemoteOpResult mirrors @kira/git-ipc's RemoteOpResult field for field.
type RemoteOpResult struct {
	OK         bool                              `json:"ok"`
	Error      *RemoteOpError                    `json:"error,omitempty"`
	Updates    []gitops.RefUpdate                `json:"updates"`
	Head       gitclient.HeadState               `json:"head"`
	InProgress *gitpreflight.InProgressOperation `json:"inProgress"`
}

// RemoteProgress mirrors @kira/git-ipc's RemoteProgress; RepoID is added here, not on gitops.Progress
// (a wire fact, not a parser one).
type RemoteProgress struct {
	RepoID  string `json:"repoId"`
	Phase   string `json:"phase"`
	Percent *int   `json:"percent,omitempty"`
	Done    *int   `json:"done,omitempty"`
	Total   *int   `json:"total,omitempty"`
	Remote  bool   `json:"remote"`
}

// RemoteDeps is what RunRemote needs beyond entry state and conn. Askpass is nil when the broker failed to
// start (the no-interposition path).
type RemoteDeps struct {
	Askpass *gitaskpass.Broker
}

// repoPrompter adapts gitaskpass.Prompter onto one Conn (the broker knows no repository). gitsession imports
// gitaskpass, a stdlib-only leaf, not the reverse.
type repoPrompter struct {
	repoID    string
	repoLabel string
	conn      *Conn
}

func (p repoPrompter) Ask(ctx context.Context, req gitaskpass.Request) (string, bool) {
	req.RepoID = p.repoID
	req.RepoLabel = p.repoLabel
	return p.conn.AskCredential(ctx, req)
}

// repoLabel is the folder name a window shows beside a prompt; a bare repo has no worktree root.
func repoLabel(s gitclient.RepoSummary) string {
	if s.Root != "" {
		return filepath.Base(s.Root)
	}
	return filepath.Base(s.GitDir)
}

// coreAskPass reads `core.askPass` lazily, once per RepoEntry, cached for the entry's life.
func (e *RepoEntry) coreAskPass(ctx context.Context) string {
	e.askPassMu.Lock()
	defer e.askPassMu.Unlock()
	if e.askPassChecked {
		return e.askPassValue
	}
	res, err := e.runAllowingExit(ctx, gitops.CoreAskPassArgs(), 0, 1)
	if err != nil {
		return ""
	}
	if res.ExitCode == 0 {
		e.askPassValue = strings.TrimSpace(string(res.Stdout))
	}
	e.askPassChecked = true
	return e.askPassValue
}

// withAskpass runs fn with the shim env, or none when the user's core.askPass or an inherited GIT_ASKPASS
// should win, there is no broker, or conn is nil (auto-fetch never prompts, structurally).
func (e *RepoEntry) withAskpass(ctx context.Context, conn *Conn, deps RemoteDeps, fn func(env []string) error) error {
	if deps.Askpass == nil || conn == nil || !deps.Askpass.ShouldInterpose(e.coreAskPass(ctx)) {
		return fn(nil)
	}
	prompter := repoPrompter{repoID: e.Summary.RepoID, repoLabel: repoLabel(e.Summary), conn: conn}
	return deps.Askpass.WithOp(ctx, prompter, func(opEnv []string) error {
		env := make([]string, 0, len(opEnv)+5)
		env = append(env, deps.Askpass.Env()...)
		env = append(env, opEnv...)
		return fn(env)
	})
}

// runRemoteSpawn runs a remote-op argv outside the read/write gate: fetch and push take no index lock and
// touch no worktree file, so they are safe beside reads or a checkout. The shared slot serializes remote ops.
func (e *RepoEntry) runRemoteSpawn(ctx context.Context, argv, env []string, onStderr func([]byte)) (gitclient.Result, error) {
	return gitclient.Run(ctx, e.Repo.Runner(), e.Repo.GitPath(), gitclient.Spec{
		Dir: repoWorkingDir(e.Summary), Args: argv, Env: env, OnStderr: onStderr, Setsid: true,
	})
}

func sPtr(s string) *string { return &s }

// readRemoteTip resolves refs/remotes/<remote>/<branch>, or nil when it does not exist.
func (e *RepoEntry) readRemoteTip(ctx context.Context, remote, branch string) (*string, error) {
	res, err := e.runAllowingExit(ctx, gitops.RemoteTipArgs(remote, branch), 0, 1)
	if err != nil {
		return nil, err
	}
	if res.ExitCode != 0 {
		return nil, nil
	}
	tip := strings.TrimSpace(string(res.Stdout))
	return &tip, nil
}

func remoteTipsEqual(current, expected *string) bool {
	if current == nil || expected == nil {
		return current == nil && expected == nil
	}
	return *current == *expected
}

// resolveUpstreamRemoteBranch trusts %(upstream), never a same-name guess: it may name any remote branch
// (`checkout -b feat origin/main`). Returns it and whether an upstream for this remote exists, else branch unchanged.
func (e *RepoEntry) resolveUpstreamRemoteBranch(ctx context.Context, remote, branch string) (remoteBranch string, hasUpstream bool, err error) {
	snapshot, err := e.refsSnapshot(ctx)
	if err != nil {
		return "", false, err
	}
	const remotePrefix = "refs/remotes/"
	for _, r := range snapshot.Branches {
		if r.ShortName != branch || r.Upstream == nil {
			continue
		}
		ref := *r.Upstream
		if !strings.HasPrefix(ref, remotePrefix) {
			break // a purely local upstream (refs/heads/<other>) is not a fetch/push target
		}
		rest := strings.TrimPrefix(ref, remotePrefix)
		idx := strings.IndexByte(rest, '/')
		if idx < 0 {
			break
		}
		if upstreamRemote := rest[:idx]; upstreamRemote == remote {
			return rest[idx+1:], true, nil
		}
		break
	}
	return branch, false, nil
}

// refSnapshot is a narrow ref-to-sha map (RefSnapshotArgs via Repo.Read), distinct from refs.go's cached
// refsSnapshot; it exists only to be diffed before and after a fetch.
func (e *RepoEntry) refSnapshot(ctx context.Context) (map[string]string, error) {
	raw, err := e.runOne(ctx, porcelain.RefSnapshotArgs())
	if err != nil {
		return nil, err
	}
	return porcelain.ParseRefSnapshot(raw)
}

// diffRefSnapshots derives RefUpdate[]: after-only is created, before-only deleted, changed is both with
// `forced` from one merge-base --is-ancestor per changed ref (tiny or empty in practice).
func (e *RepoEntry) diffRefSnapshots(ctx context.Context, before, after map[string]string) ([]gitops.RefUpdate, error) {
	updates := []gitops.RefUpdate{}
	for ref, afterSha := range after {
		beforeSha, existedBefore := before[ref]
		if !existedBefore {
			updates = append(updates, gitops.RefUpdate{Ref: ref, From: nil, To: sPtr(afterSha)})
			continue
		}
		if beforeSha == afterSha {
			continue
		}
		forced, err := e.wasForced(ctx, beforeSha, afterSha)
		if err != nil {
			return nil, err
		}
		updates = append(updates, gitops.RefUpdate{Ref: ref, From: sPtr(beforeSha), To: sPtr(afterSha), Forced: forced})
	}
	for ref, beforeSha := range before {
		if _, stillExists := after[ref]; !stillExists {
			updates = append(updates, gitops.RefUpdate{Ref: ref, From: sPtr(beforeSha), To: nil})
		}
	}
	return updates, nil
}

// wasForced runs `merge-base --is-ancestor <before> <after>`: exit 0 is a fast-forward, exit 1 forced.
func (e *RepoEntry) wasForced(ctx context.Context, before, after string) (bool, error) {
	res, err := e.runAllowingExit(ctx, gitops.IsAncestorArgs(before, after), 0, 1)
	if err != nil {
		return false, err
	}
	return res.ExitCode != 0, nil
}

// remoteResultNoSpawn answers a refusal that never reaches a write, still reading back head and in-progress
// so the UI banner cannot go stale.
func (e *RepoEntry) remoteResultNoSpawn(ctx context.Context, opErr *RemoteOpError) (RemoteOpResult, error) {
	_, inProgress, serr := e.statusAndInProgress(ctx)
	if serr != nil {
		return RemoteOpResult{}, serr
	}
	head, herr := e.Head(ctx)
	if herr != nil {
		return RemoteOpResult{}, herr
	}
	return RemoteOpResult{OK: false, Error: opErr, Updates: []gitops.RefUpdate{}, Head: head, InProgress: inProgress}, nil
}

// RunRemote: claim the shared slot (OperationInProgress), re-check protected branches (ProtectedBranch),
// forcePush re-reads the remote tip against expectedRemoteTip (LeaseViolation), interpose askpass unless
// the conn is nil, spawn, always read back head and in-progress. ctx is detached by gitrpc and wrapped in
// the entry's WithCancel.
func (e *RepoEntry) RunRemote(ctx context.Context, conn *Conn, params RemoteOpParams, deps RemoteDeps) (result RemoteOpResult, runErr error) {
	// A nil conn is auto-fetch: background, never logged here (autoFetchTick logs its stop).
	var logOp *oplog.Op
	if conn != nil {
		logOp = e.startOp(ctx, params.Kind, conn.ClientLabel)
		defer func() {
			finishRemoteResult(logOp, result, runErr)
			if runErr == nil && result.OK && (params.Kind == "fetch" || params.Kind == "pull") {
				e.rearmAutoFetch()
			}
		}()
		ctx = oplog.WithOp(ctx, logOp)
	}
	opCtx, cancel := context.WithCancel(ctx)
	if !e.remoteOp.claim(params.Kind, cancel, false) {
		cancel()
		return e.remoteResultNoSpawn(ctx, &RemoteOpError{
			Kind: "OperationInProgress", Message: "another remote operation is already running on this repository",
		})
	}
	// Unregister the cancel before freeing the slot: a late cancel must never hit the next op.
	defer func() {
		logOp.ClearCancel()
		e.remoteOp.release()
		cancel()
	}()
	// teardown's forceCancel finds nothing claimed before this point, so a claim made after
	// teardown would run an uncancellable spawn on a dead entry.
	if err := e.errIfTornDown(); err != nil {
		return RemoteOpResult{}, err
	}

	protectedBranches, _, _ := e.settings()

	// Resolve the upstream remote branch once for forcePush: the protected-branch gate, lease check and push
	// spawn would otherwise resolve it separately and could disagree if config changes mid-flight. Unused for other kinds.
	var forcePushRemoteBranch string
	if params.Kind == "forcePush" && params.RemoteBranch != "" {
		forcePushRemoteBranch = params.RemoteBranch
	} else if params.Kind == "forcePush" {
		remoteBranch, _, uerr := e.resolveUpstreamRemoteBranch(ctx, params.Remote, params.Branch)
		if uerr != nil {
			return RemoteOpResult{}, uerr
		}
		forcePushRemoteBranch = remoteBranch
	}

	if params.Kind == "forcePush" || params.Kind == "deleteRemoteBranch" {
		// Check the upstream's branch, not params.Branch: runPushFamily pushes to resolveUpstreamRemoteBranch's
		// result, so the local name let a force-push skip the protected-branch confirmation. deleteRemoteBranch already names it.
		checkBranch := params.Branch
		if params.Kind == "forcePush" {
			checkBranch = forcePushRemoteBranch
		}
		if match := gitpreflight.MatchProtectedBranch(checkBranch, protectedBranches); match != nil && params.ConfirmToken != checkBranch {
			return e.remoteResultNoSpawn(ctx, &RemoteOpError{
				Kind:    "ProtectedBranch",
				Message: fmt.Sprintf("%s is protected by %q — type the branch name to confirm", checkBranch, match.Pattern),
			})
		}
	}

	if params.Kind == "forcePush" {
		// The lease re-check must compare against the same remote-side ref PushPreflight quoted expectedRemoteTip
		// from; a differently-named upstream makes both sides nil and passes the lease before pushing to the wrong destination.
		currentTip, err := e.readRemoteTip(ctx, params.Remote, forcePushRemoteBranch)
		if err != nil {
			return RemoteOpResult{}, err
		}
		if !remoteTipsEqual(currentTip, params.ExpectedRemoteTip) {
			return e.remoteResultNoSpawn(ctx, &RemoteOpError{
				Kind: "LeaseViolation", Message: "the remote branch moved since this push was reviewed",
			})
		}
	}

	// Every remaining path spawns git that can touch refs: drop the shared caches synchronously on every exit
	// rather than wait for the watcher's debounce.
	defer e.invalidateAfterWrite()

	progressEmit := func(p gitops.Progress) {
		if conn == nil {
			return
		}
		conn.Emit("remote.progress", RemoteProgress{
			RepoID: e.Summary.RepoID, Phase: p.Phase, Percent: p.Percent, Done: p.Done, Total: p.Total, Remote: p.Remote,
		})
	}
	parser := gitops.NewProgressParser(gitops.Throttle(progressEmit, 100*time.Millisecond, time.Now))
	onStderr := func(chunk []byte) { parser.Write(chunk) }

	// ctx (never cancelled by remote.cancel; only opCtx is) serves the reads that must happen even after a
	// cancel: the ref-snapshot reads bracketing a fetch and the final read-back. Only the git spawn takes opCtx.
	var updates []gitops.RefUpdate
	var opErr *RemoteOpError
	var spawnErr error

	switch params.Kind {
	case "fetch":
		e.remoteOp.setKillable(true)
		logOp.SetCancel(e.CancelRemote)
		updates, opErr, spawnErr = e.runFetch(ctx, opCtx, conn, deps, params, onStderr)
	case "push", "forcePush", "deleteRemoteBranch":
		updates, opErr, spawnErr = e.runPushFamily(opCtx, conn, deps, params, forcePushRemoteBranch, onStderr)
	case "pull":
		updates, opErr, spawnErr = e.runPullOp(ctx, opCtx, conn, deps, params, onStderr)
	default:
		return RemoteOpResult{}, fmt.Errorf("gitsession: remote.run: unrecognised kind %q", params.Kind)
	}
	if spawnErr != nil {
		return RemoteOpResult{}, spawnErr
	}

	_, inProgress, head, _ := e.readBackAfterWrite(ctx)

	return RemoteOpResult{OK: opErr == nil, Error: opErr, Updates: nonNil(updates), Head: head, InProgress: inProgress}, nil
}

// runFetch executes a plain fetch, killable, no gate. roCtx (not cancelled by remote.cancel) serves the
// ref-snapshot reads bracketing the spawn, so landed updates still report after a cancel; only the spawn takes spawnCtx.
func (e *RepoEntry) runFetch(roCtx, spawnCtx context.Context, conn *Conn, deps RemoteDeps, params RemoteOpParams, onStderr func([]byte)) ([]gitops.RefUpdate, *RemoteOpError, error) {
	before, err := e.refSnapshot(roCtx)
	if err != nil {
		return nil, nil, err
	}

	argv := gitops.FetchArgs(params.Remote, params.Prune, params.PruneTags)
	if len(params.Refspecs) > 0 {
		argv = gitops.FetchRefspecsArgs(params.Remote, params.Refspecs)
	}
	var res gitclient.Result
	if err := e.withAskpass(spawnCtx, conn, deps, func(env []string) error {
		r, rerr := e.runRemoteSpawn(spawnCtx, argv, env, onStderr)
		res = r
		return rerr
	}); err != nil && spawnCtx.Err() == nil {
		// A cancel landing before the spawn starts surfaces as a ctx error; it reports as Cancelled below.
		return nil, nil, err
	}

	after, err := e.refSnapshot(roCtx)
	if err != nil {
		return nil, nil, err
	}
	updates, err := e.diffRefSnapshots(roCtx, before, after)
	if err != nil {
		return nil, nil, err
	}

	if spawnCtx.Err() != nil {
		return updates, &RemoteOpError{Kind: "Cancelled", Message: "the fetch was cancelled"}, nil
	}
	if res.ExitCode != 0 {
		kind, message := gitops.ClassifyRemoteError("", string(res.Stderr), res.ExitCode)
		return updates, &RemoteOpError{Kind: kind, Message: message}, nil
	}
	return updates, nil, nil
}

// runPushFamily runs push/forcePush/deleteRemoteBranch with --porcelain, never killable (the remote may
// have accepted it). forcePushRemoteBranch is RunRemote's resolveUpstreamRemoteBranch result, used only for forcePush.
func (e *RepoEntry) runPushFamily(ctx context.Context, conn *Conn, deps RemoteDeps, params RemoteOpParams, forcePushRemoteBranch string, onStderr func([]byte)) ([]gitops.RefUpdate, *RemoteOpError, error) {
	var argv []string
	switch params.Kind {
	case "push":
		remoteBranch := params.RemoteBranch
		if remoteBranch == "" {
			var err error
			remoteBranch, _, err = e.resolveUpstreamRemoteBranch(ctx, params.Remote, params.Branch)
			if err != nil {
				return nil, nil, err
			}
		}
		argv = gitops.PushArgs(params.Remote, params.Branch, remoteBranch, params.SetUpstream)
	case "forcePush":
		argv = gitops.ForcePushArgs(params.Remote, params.Branch, forcePushRemoteBranch, params.PlainForce)
	default: // deleteRemoteBranch: params.Branch already names the remote branch (picked from the remote-branch list)
		argv = gitops.DeleteRemoteBranchArgs(params.Remote, params.Branch)
	}

	var res gitclient.Result
	if err := e.withAskpass(ctx, conn, deps, func(env []string) error {
		r, rerr := e.runRemoteSpawn(ctx, argv, env, onStderr)
		res = r
		return rerr
	}); err != nil {
		return nil, nil, err
	}

	statuses, perr := gitops.ParsePushPorcelain(res.Stdout)
	if perr != nil {
		return nil, nil, perr
	}
	updates := gitops.PushUpdates(statuses)

	if ctx.Err() != nil {
		return updates, &RemoteOpError{Kind: "Cancelled", Message: "the push was cancelled"}, nil
	}
	if res.ExitCode == 0 {
		return updates, nil, nil
	}

	porcelainReason := ""
	for _, s := range statuses {
		if s.Flag == '!' && s.Reason != "" {
			porcelainReason = s.Reason
			break
		}
	}
	kind, message := gitops.ClassifyRemoteError(porcelainReason, string(res.Stderr), res.ExitCode)
	opErr := &RemoteOpError{Kind: kind, Message: message}
	if kind == "HookRejected" {
		if rm := gitops.ExtractRemoteMessage(string(res.Stderr)); rm != "" {
			opErr.RemoteMessage = &rm
		}
	}
	return updates, opErr, nil
}

// runPullOp executes two tracked steps: fetch the one branch (killable), then exactly one of merge --ff-only,
// merge --no-edit or rebase against the fetched tracking ref (never killable: a local write gated by Repo.Write).
func (e *RepoEntry) runPullOp(roCtx, spawnCtx context.Context, conn *Conn, deps RemoteDeps, params RemoteOpParams, onStderr func([]byte)) ([]gitops.RefUpdate, *RemoteOpError, error) {
	e.remoteOp.setKillable(true)
	oplog.OpFrom(roCtx).SetCancel(e.CancelRemote)

	remoteBranch, _, uerr := e.resolveUpstreamRemoteBranch(roCtx, params.Remote, params.Branch)
	if uerr != nil {
		return nil, nil, uerr
	}

	before, err := e.refSnapshot(roCtx)
	if err != nil {
		return nil, nil, err
	}
	fetchArgv := gitops.FetchRefspecArgs(params.Remote, remoteBranch, params.Prune)
	var fetchRes gitclient.Result
	if err := e.withAskpass(spawnCtx, conn, deps, func(env []string) error {
		r, rerr := e.runRemoteSpawn(spawnCtx, fetchArgv, env, onStderr)
		fetchRes = r
		return rerr
	}); err != nil {
		return nil, nil, err
	}
	after, err := e.refSnapshot(roCtx)
	if err != nil {
		return nil, nil, err
	}
	updates, err := e.diffRefSnapshots(roCtx, before, after)
	if err != nil {
		return nil, nil, err
	}

	if spawnCtx.Err() != nil {
		return updates, &RemoteOpError{Kind: "Cancelled", Message: "the pull was cancelled"}, nil
	}
	if fetchRes.ExitCode != 0 {
		kind, message := gitops.ClassifyRemoteError("", string(fetchRes.Stderr), fetchRes.ExitCode)
		return updates, &RemoteOpError{Kind: kind, Message: message}, nil
	}

	// Past this point the op is a local write and is never killable again.
	e.remoteOp.setKillable(false)
	oplog.OpFrom(roCtx).ClearCancel()

	upstream := "refs/remotes/" + params.Remote + "/" + remoteBranch
	var integrateArgv []string
	switch gitpreflight.PullStrategy(params.Strategy) {
	case gitpreflight.PullMerge:
		integrateArgv = gitops.MergeArgs(upstream)
	case gitpreflight.PullRebase:
		integrateArgv = gitops.RebaseArgs(upstream, params.RebaseMerges)
	default:
		integrateArgv = gitops.MergeFFOnlyArgs(upstream)
	}

	var opErr *RemoteOpError
	writeErr := e.Repo.Write(roCtx, func(wctx context.Context) error {
		// The fetch can take arbitrarily long and another window may check out a different branch; e.Head's cache
		// lags the debounced watcher. Re-resolve HEAD uncached inside Repo.Write, right before the spawn.
		head, herr := gitclient.ResolveHead(wctx, e.Repo.Runner(), e.Repo.GitPath(), repoWorkingDir(e.Summary))
		if herr != nil {
			return herr
		}
		if head.Kind != "branch" || head.Name != params.Branch {
			opErr = &RemoteOpError{
				Kind:    "BranchChanged",
				Message: fmt.Sprintf("%s is no longer checked out — the pull was not applied", params.Branch),
			}
			return nil
		}

		res, rerr := gitclient.Run(wctx, e.Repo.Runner(), e.Repo.GitPath(), gitclient.Spec{
			Dir: repoWorkingDir(e.Summary), Args: integrateArgv, ReadOnly: false,
			// G8: a local write (merge/rebase), not the fetch: a signing passphrase prompt or merge driver would hang
			// Repo.Write and block every window's reads on this repository.
			Setsid: true,
		})
		if rerr != nil {
			return rerr
		}
		if res.ExitCode != 0 {
			// git 2.43: a merge conflict's CONFLICT line goes to stdout, a rebase's "could not apply" to stderr;
			// combine so ClassifyOpError's stderr-only Conflict row sees either.
			combined := string(res.Stdout) + "\n" + string(res.Stderr)
			kind, message := gitops.ClassifyRemoteError("", combined, res.ExitCode)
			opErr = &RemoteOpError{Kind: kind, Message: message}
		}
		return nil
	})
	if writeErr != nil {
		return updates, nil, writeErr
	}
	return updates, opErr, nil
}

// parseAheadBehind parses `rev-list --left-right --count` output "A\tB\n".
func parseAheadBehind(raw []byte) (ahead, behind int, err error) {
	fields := strings.Fields(strings.TrimSpace(string(raw)))
	if len(fields) != 2 {
		return 0, 0, fmt.Errorf("gitsession: ahead/behind output has %d fields, want 2: %q", len(fields), raw)
	}
	if ahead, err = strconv.Atoi(fields[0]); err != nil {
		return 0, 0, err
	}
	if behind, err = strconv.Atoi(fields[1]); err != nil {
		return 0, 0, err
	}
	return ahead, behind, nil
}

// PushPreflight uses the remote-tracking ref (named via resolveUpstreamRemoteBranch, so a differently-named
// upstream is found) as upstream: none or pruned is wouldSetUpstream. Ahead/behind read only once the ref exists.
func (e *RepoEntry) PushPreflight(ctx context.Context, remote, branch string) (gitpreflight.PushPreflight, error) {
	remoteBranch, _, uerr := e.resolveUpstreamRemoteBranch(ctx, remote, branch)
	if uerr != nil {
		return gitpreflight.PushPreflight{}, uerr
	}
	return e.PushPreflightTo(ctx, remote, branch, remoteBranch)
}

// PushPreflightTo is PushPreflight against an explicit remote branch name.
func (e *RepoEntry) PushPreflightTo(ctx context.Context, remote, branch, remoteBranch string) (gitpreflight.PushPreflight, error) {
	protectedBranches, _, _ := e.settings()

	tipRes, err := e.runAllowingExit(ctx, gitops.RemoteTipArgs(remote, remoteBranch), 0, 1)
	if err != nil {
		return gitpreflight.PushPreflight{}, err
	}

	var remoteTip, upstream *string
	var ahead, behind int
	if tipRes.ExitCode == 0 {
		tip := strings.TrimSpace(string(tipRes.Stdout))
		remoteTip = &tip
		ref := "refs/remotes/" + remote + "/" + remoteBranch
		upstream = &ref

		abRaw, abErr := e.runOne(ctx, gitops.AheadBehindArgs("refs/heads/"+branch, ref))
		if abErr != nil {
			return gitpreflight.PushPreflight{}, abErr
		}
		ahead, behind, err = parseAheadBehind(abRaw)
		if err != nil {
			return gitpreflight.PushPreflight{}, err
		}
	}

	return gitpreflight.ClassifyPush(gitpreflight.ClassifyPushInput{
		// Protected-branch matching runs against the branch the push targets on the remote, not the local name.
		Branch: remoteBranch, Upstream: upstream, Ahead: ahead, Behind: behind,
		RemoteTip: remoteTip, ProtectedBranches: protectedBranches,
	}), nil
}

// parsePullConfig parses PullConfigArgs' `--null` output: NUL-terminated records, key and value split by a newline.
func parsePullConfig(raw []byte, branch string) gitpreflight.PullConfigValues {
	var cfg gitpreflight.PullConfigValues
	branchKey := "branch." + branch + ".rebase"
	for _, rec := range strings.Split(string(raw), "\x00") {
		if rec == "" {
			continue
		}
		parts := strings.SplitN(rec, "\n", 2)
		if len(parts) != 2 {
			continue
		}
		key, value := parts[0], parts[1]
		switch key {
		case branchKey:
			v := value
			cfg.BranchRebase = &v
		case "pull.rebase":
			v := value
			cfg.PullRebase = &v
		case "pull.ff":
			v := value
			cfg.PullFf = &v
		}
	}
	return cfg
}

// PullPreflight is remote.pullPreflight: one config --null --get-regexp spawn feeds the strategy ladder;
// upstream/ahead/behind come from the branch's for-each-ref row (the %(upstream) fields refs.list computes).
func (e *RepoEntry) PullPreflight(ctx context.Context, branch, strategySetting string) (gitpreflight.PullPreflight, error) {
	cfgRaw, err := e.runAllowingExit(ctx, gitops.PullConfigArgs(branch), 0, 1)
	if err != nil {
		return gitpreflight.PullPreflight{}, err
	}
	cfg := parsePullConfig(cfgRaw.Stdout, branch)
	strategy, source := gitpreflight.ResolvePullStrategy(nil, strategySetting, cfg)
	rebaseMerges := gitpreflight.ResolveRebaseMerges(strategy, source, cfg)

	snapshot, err := e.refsSnapshot(ctx)
	if err != nil {
		return gitpreflight.PullPreflight{}, err
	}
	var upstream *string
	var ahead, behind int
	for _, r := range snapshot.Branches {
		if r.ShortName != branch {
			continue
		}
		upstream = r.Upstream
		if track, ok := r.Track.(porcelain.RefTrack); ok {
			ahead, behind = track.Ahead, track.Behind
		}
		break
	}

	statusResult, _, err := e.statusAndInProgress(ctx)
	if err != nil {
		return gitpreflight.PullPreflight{}, err
	}
	dirty := len(gitpreflight.DirtyPaths(statusResult)) > 0

	return gitpreflight.ClassifyPull(gitpreflight.ClassifyPullInput{
		Strategy: strategy, Source: source, RebaseMerges: rebaseMerges,
		Upstream: upstream, Ahead: ahead, Behind: behind, Dirty: dirty,
	}), nil
}
