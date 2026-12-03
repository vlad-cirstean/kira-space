package gitsession

import (
	"context"
	"errors"
	"fmt"
	"log/slog"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitops"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitpreflight"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
)

// ErrInvalidOpArg: read-side RPCs run client ref/sha/name through validRefArg (non-empty, no leading "-");
// op.run's write path lacked it though prepare* splice fields into argv the same way. A leading "-" would
// be read by git as a flag, at any argv position.
var ErrInvalidOpArg = errors.New("gitsession: op.run: argument must not be empty or begin with '-'")

// validOpArg is ErrInvalidOpArg's own check, called at each prepare* function's own point of use
// — deliberately not one blanket check in RunOp, since which OpRequest fields matter (and whether
// a given field is even required to be non-empty) is entirely kind-specific, the same reason
// opTable dispatches Prepare per kind at all.
func validOpArg(field, value string) error {
	if value == "" || strings.HasPrefix(value, "-") {
		return fmt.Errorf("%w (%s)", ErrInvalidOpArg, field)
	}
	return nil
}

// OpRequest decodes @kira/git-ipc's OpRequest union into one struct (absent fields decode to zero values no
// served Prepare reads). Only fields of the thirteen served kinds are declared; tagPush/tagDeleteRemote are
// unserved (no askpass wiring in RunOp's write path), and opTable rejects unlisted kinds before any field
// is read.
type OpRequest struct {
	Kind string `json:"kind"`

	Target              string `json:"target,omitempty"` // checkout, tagCreate
	Mode                string `json:"mode,omitempty"`   // checkout: "switch" | "detach"
	DiscardLocalChanges bool   `json:"discardLocalChanges,omitempty"`
	// AutoStash is the checkout addition: prepend a whole-tree `stash push [-u]` tagged with the
	// CURRENT branch, so the switch cannot be blocked by a dirty tree. Never popped back.
	AutoStash bool `json:"autoStash,omitempty"` // checkout

	Name       string  `json:"name,omitempty"` // branchCreate/branchDelete/tagCreate/tagDelete
	StartPoint string  `json:"startPoint,omitempty"`
	Checkout   bool    `json:"checkout,omitempty"`
	Track      *string `json:"track,omitempty"`

	Force bool `json:"force,omitempty"` // branchDelete, tagCreate

	From string `json:"from,omitempty"` // branchRename
	To   string `json:"to,omitempty"`
	// UnsetUpstream drops the renamed branch's tracking ref after the rename; Go callers only.
	UnsetUpstream bool `json:"-"`

	Message *string `json:"message,omitempty"` // tagCreate

	// G17: the five stash kinds' own fields. Message is reused as-is (already declared above, for
	// tagCreate — the JSON tag already matches stashPush's own `message: string | undefined`).
	IncludeUntracked bool     `json:"includeUntracked,omitempty"` // stashPush
	KeepIndex        bool     `json:"keepIndex,omitempty"`        // stashPush
	Paths            []string `json:"paths,omitempty"`            // stashPush
	Sha              string   `json:"sha,omitempty"`              // stashApply/stashPop/stashDrop/stashBranch
	Index            int      `json:"index,omitempty"`            // stashPop/stashDrop/stashBranch
	RestoreIndex     bool     `json:"restoreIndex,omitempty"`     // stashApply/stashPop
	Branch           string   `json:"branch,omitempty"`           // stashBranch

	// ConfirmToken is worktreeRemove's typed confirmation (the worktree's basename), re-checked
	// host-side against a fresh recompute. A pointer: the wire's own `string | undefined`.
	ConfirmToken *string `json:"confirmToken,omitempty"` // worktreeRemove

	// Path is worktreeAdd's target path and worktreeRemove's worktree, absolute (the client resolves
	// against the repo root). Mode/Branch/StartPoint/Force are reused: Mode is
	// "existingBranch"|"newBranch"|"detach"; prepareWorktreeRemove ignores the client's Force and
	// recomputes it from the preflight verdict (fail safe).
	Path string `json:"path,omitempty"` // worktreeAdd, worktreeRemove
}

// OpError mirrors @kira/git-ipc's own op.run per-op error shape.
type OpError struct {
	Kind    string `json:"kind"`
	Message string `json:"message"`
}

// OpResult mirrors @kira/git-ipc's own OpResult field for field (encoding rule).
type OpResult struct {
	OK         bool                              `json:"ok"`
	Error      *OpError                          `json:"error,omitempty"`
	Head       gitclient.HeadState               `json:"head"`
	InProgress *gitpreflight.InProgressOperation `json:"inProgress"`
}

// ErrUnservedOpKind is RunOp's answer for an OpRequest.Kind not present in opTable — two of
// OpRequest's twenty-four kinds (tagPush/tagDeleteRemote) are unserved and unassigned — gitrpc
// maps this to E_UNKNOWN_METHOD naming the kind — never a stub, never a silent success.
type ErrUnservedOpKind struct{ Kind string }

func (e ErrUnservedOpKind) Error() string {
	return "gitsession: op.run: " + e.Kind + " is not served yet"
}

// prepared is #prepareOp's own return shape (opSpec.Prepare): the argv sequence to write and
// earlyError for a refusal that never reaches a write at all.
type prepared struct {
	argvList   [][]string
	earlyError *OpError
	// autoStashApplied is prepareCheckout's own signal: true exactly
	// when argvList's own first entry is the auto-stash's `stash push` — RunOp uses it to enrich
	// a later argv's own failure message with "your changes were stashed", rather than leaving
	// that fact silent, once a real stash exists to point to.
	autoStashApplied bool
	// partialNote names what already landed when a later argv fails (failedAt > 0); empty falls
	// back to a generic sentence.
	partialNote string
}

// opSpec is one opTable entry.
type opSpec struct {
	Prepare func(ctx context.Context, e *RepoEntry, op OpRequest) (prepared, error)
	// Reclassify is nil for most kinds. When set it runs after the write loop and RunOp's post-write status
	// read, with the stderr-only OpError (nil on clean exit), fresh status and in-progress operation. An
	// empty cherry-pick differs only by CHERRY_PICK_HEAD, in the in-progress classification. Returns the
	// OpError RunOp reports.
	Reclassify func(opErr *OpError, status porcelain.StatusResult, inProgress *gitpreflight.InProgressOperation) *OpError
}

// opTable serves OpRequest's kinds; a kind not present answers ErrUnservedOpKind, never a stub.
var opTable = map[string]opSpec{
	"checkout":       {Prepare: prepareCheckout},
	"branchCreate":   {Prepare: prepareBranchCreate},
	"branchDelete":   {Prepare: prepareBranchDelete},
	"branchRename":   {Prepare: prepareBranchRename},
	"tagCreate":      {Prepare: prepareTagCreate},
	"tagDelete":      {Prepare: prepareTagDelete},
	"stashPush":      {Prepare: prepareStashPush},
	"stashApply":     {Prepare: prepareStashApply, Reclassify: reclassifyStashPop},
	"stashPop":       {Prepare: prepareStashPop, Reclassify: reclassifyStashPop},
	"stashDrop":      {Prepare: prepareStashDrop},
	"stashBranch":    {Prepare: prepareStashBranch},
	"worktreeAdd":    {Prepare: prepareWorktreeAdd},
	"worktreeRemove": {Prepare: prepareWorktreeRemove},
}

// prepareCheckout with AutoStash prepends a whole-tree `stash push [-u]` to the switch argv, both under
// RunOp's one e.Repo.Write (runWriteArgvList), so no window where the tree is stashed and the switch never
// ran. If the switch fails after the stash, RunOp appends the stash ref to the error (autoStashApplied).
// Never pops back: cross-branch apply is the user's recovery.
func prepareCheckout(ctx context.Context, e *RepoEntry, op OpRequest) (prepared, error) {
	// op.Target reaches SwitchArgs/SwitchDetachArgs/SwitchCreateTrackingArgs as a bare argv token
	// below — unresolved (the "sha" fallback in resolveCheckoutTarget) when it does not match a
	// known branch/tag/remote-branch name, so a leading "-" was never screened out on this path
	// the way it is for the read-side RPCs.
	if err := validOpArg("target", op.Target); err != nil {
		return prepared{}, err
	}

	// step 1: refuse both at once, no write at all. Guessing which the user meant would be worse
	// than asking again.
	if op.AutoStash && op.DiscardLocalChanges {
		return prepared{earlyError: &OpError{
			Kind:    "Unknown",
			Message: "Choose either discarding local changes or stashing them, not both.",
		}}, nil
	}

	snapshot, err := e.refsSnapshot(ctx)
	if err != nil {
		return prepared{}, err
	}
	resolved := resolveCheckoutTarget(snapshot, op.Target)
	discard := op.DiscardLocalChanges

	var switchArgv []string
	switch {
	case op.Mode == "detach" || resolved.Kind == "tag" || resolved.Kind == "sha":
		switchArgv = gitops.SwitchDetachArgs(resolved.Name, discard)
	case resolved.Kind == "remoteBranch":
		branch := localNameForRemoteBranch(resolved.Name)
		switchArgv = gitops.SwitchCreateTrackingArgs(branch, resolved.Name, discard)
	default:
		switchArgv = gitops.SwitchArgs(resolved.Name, discard)
	}

	if !op.AutoStash {
		return prepared{argvList: [][]string{switchArgv}}, nil
	}

	// A host-side in-progress re-check BEFORE any argv is built —
	// `stash push` during a conflicted merge exits non-zero with EMPTY stderr, which
	// ClassifyOpError would misclassify as Unknown. A pre-flight is advice, not a lock; a dialog
	// can sit open arbitrarily long between the pre-flight read and this write.
	statusResult, inProgress, err := e.statusAndInProgress(ctx)
	if err != nil {
		return prepared{}, err
	}
	if inProgress != nil {
		return prepared{earlyError: &OpError{
			Kind:    "OperationInProgress",
			Message: gitpreflight.DescribeInProgress(inProgress) + " is in progress — finish or abort it before switching.",
		}}, nil
	}

	// Recompute dirtiness from THIS status read, never the client's claim — a stale pre-flight
	// could otherwise stash a tree that has since gone clean (`stash push` on a clean tree prints
	// "No local changes to save" and creates no entry, which would be a
	// confusing no-op announcement). Nothing dirty -> omit the stash argv entirely.
	dirty := gitpreflight.DirtyPaths(statusResult)
	if len(dirty) == 0 {
		return prepared{argvList: [][]string{switchArgv}}, nil
	}

	// step 4: derive -u server-side — the common case (tracked-only dirt) does not sweep
	// untracked build output; the untracked-blocked case cannot block without it.
	includeUntracked := false
	for _, d := range dirty {
		if !d.Tracked {
			includeUntracked = true
			break
		}
	}

	// step 5: the message is tagged with the CURRENT branch by git's own reflog-subject convention
	// ("On <currentBranch>: auto-stash: switching to <target>") — resolved.Name is the TARGET
	// this switch is headed to, which is what belongs in the message text itself.
	msg := gitops.AutoStashMessage(resolved.Name)
	stashArgv := gitops.StashPushArgs(&msg, includeUntracked, false, nil)
	return prepared{argvList: [][]string{stashArgv, switchArgv}, autoStashApplied: true}, nil
}

func prepareBranchCreate(_ context.Context, _ *RepoEntry, op OpRequest) (prepared, error) {
	if err := validOpArg("name", op.Name); err != nil {
		return prepared{}, err
	}
	if err := validOpArg("startPoint", op.StartPoint); err != nil {
		return prepared{}, err
	}
	if op.Track != nil {
		if err := validOpArg("track", *op.Track); err != nil {
			return prepared{}, err
		}
	}
	create := gitops.BranchCreateArgs(op.Name, op.StartPoint)
	if op.Checkout {
		create = gitops.BranchCreateAndSwitchArgs(op.Name, op.StartPoint)
	}
	argvList := [][]string{create}
	if op.Track != nil {
		argvList = append(argvList, gitops.BranchSetUpstreamArgs(op.Name, *op.Track))
	}
	p := prepared{argvList: argvList}
	if op.Track != nil {
		p.partialNote = fmt.Sprintf("Branch %s was created; setting its upstream failed.", op.Name)
	}
	return p, nil
}

// prepareBranchDelete is branchDelete's own Prepare.
func prepareBranchDelete(ctx context.Context, e *RepoEntry, op OpRequest) (prepared, error) {
	if err := validOpArg("name", op.Name); err != nil {
		return prepared{}, err
	}
	return prepared{argvList: [][]string{gitops.BranchDeleteArgs(op.Name, op.Force)}}, nil
}

// prepareBranchRename is branchRename's own Prepare: `git branch -m` moves the whole
// branch.<name>.* config section itself.
func prepareBranchRename(_ context.Context, _ *RepoEntry, op OpRequest) (prepared, error) {
	if err := validOpArg("from", op.From); err != nil {
		return prepared{}, err
	}
	if err := validOpArg("to", op.To); err != nil {
		return prepared{}, err
	}
	argv := [][]string{gitops.BranchRenameArgs(op.From, op.To)}
	if op.UnsetUpstream {
		argv = append(argv, gitops.BranchUnsetUpstreamArgs(op.To))
	}
	return prepared{argvList: argv}, nil
}

func prepareTagCreate(_ context.Context, _ *RepoEntry, op OpRequest) (prepared, error) {
	if err := validOpArg("name", op.Name); err != nil {
		return prepared{}, err
	}
	if err := validOpArg("target", op.Target); err != nil {
		return prepared{}, err
	}
	return prepared{argvList: [][]string{gitops.TagCreateArgs(op.Name, op.Target, op.Message, op.Force)}}, nil
}

func prepareTagDelete(ctx context.Context, e *RepoEntry, op OpRequest) (prepared, error) {
	if err := validOpArg("name", op.Name); err != nil {
		return prepared{}, err
	}
	return prepared{argvList: [][]string{gitops.TagDeleteArgs(op.Name)}}, nil
}

func prepareStashPush(_ context.Context, _ *RepoEntry, op OpRequest) (prepared, error) {
	return prepared{argvList: [][]string{gitops.StashPushArgs(op.Message, op.IncludeUntracked, op.KeepIndex, op.Paths)}}, nil
}

func prepareStashApply(_ context.Context, _ *RepoEntry, op OpRequest) (prepared, error) {
	if err := validOpArg("sha", op.Sha); err != nil {
		return prepared{}, err
	}
	return prepared{argvList: [][]string{gitops.StashApplyArgs(op.Sha, op.RestoreIndex)}}, nil
}

// stashPositionMismatch verifies `rev-parse stash@{index} == sha` immediately before a
// position-addressed write (pop/drop/branch — none of the three can address by sha alone), per
// the contract's own "the service verifies... immediately before writing" convention
// (contract.ts:603-604).
func stashPositionMismatch(ctx context.Context, e *RepoEntry, index int, sha string) (*OpError, error) {
	res, err := e.runAllowingExit(ctx, gitops.StashRevParseArgs(index), 0, 1)
	if err != nil {
		return nil, err
	}
	got := strings.TrimSpace(string(res.Stdout))
	if res.ExitCode != 0 || got != sha {
		return &OpError{
			Kind:    "NotFound",
			Message: fmt.Sprintf("stash@{%d} no longer matches the stash you selected — the list may have changed.", index),
		}, nil
	}
	return nil, nil
}

func prepareStashPop(ctx context.Context, e *RepoEntry, op OpRequest) (prepared, error) {
	mismatch, err := stashPositionMismatch(ctx, e, op.Index, op.Sha)
	if err != nil {
		return prepared{}, err
	}
	if mismatch != nil {
		return prepared{earlyError: mismatch}, nil
	}
	return prepared{argvList: [][]string{gitops.StashPopArgs(op.Index, op.RestoreIndex)}}, nil
}

func prepareStashDrop(ctx context.Context, e *RepoEntry, op OpRequest) (prepared, error) {
	mismatch, err := stashPositionMismatch(ctx, e, op.Index, op.Sha)
	if err != nil {
		return prepared{}, err
	}
	if mismatch != nil {
		return prepared{earlyError: mismatch}, nil
	}
	return prepared{argvList: [][]string{gitops.StashDropArgs(op.Index)}}, nil
}

func prepareStashBranch(ctx context.Context, e *RepoEntry, op OpRequest) (prepared, error) {
	// op.Branch reaches StashBranchArgs as a bare argv token; the stash addresses by position,
	// verified fresh by stashPositionMismatch, never by op.Sha itself.
	if err := validOpArg("branch", op.Branch); err != nil {
		return prepared{}, err
	}
	mismatch, err := stashPositionMismatch(ctx, e, op.Index, op.Sha)
	if err != nil {
		return prepared{}, err
	}
	if mismatch != nil {
		return prepared{earlyError: mismatch}, nil
	}
	return prepared{argvList: [][]string{gitops.StashBranchArgs(op.Branch, op.Index)}}, nil
}

// reclassifyStashPop: a conflicting pop/apply writes to stdout and leaves stderr empty, so the stderr-only
// ClassifyOpError said "Unknown"; the post-write status read tells a real conflict apart. The third
// parameter is unused.
func reclassifyStashPop(opErr *OpError, status porcelain.StatusResult, _ *gitpreflight.InProgressOperation) *OpError {
	if opErr == nil {
		return nil
	}
	if opErr.Kind == "UntrackedWouldBeOverwritten" {
		return &OpError{Kind: "StashUntrackedCollision", Message: opErr.Message}
	}
	if len(gitpreflight.UnmergedPaths(status)) > 0 {
		// Probe 5: the stash is ALWAYS kept on a conflicting pop/apply — never a second write, never
		// a drop. The contract's own OpErrorKind doc comment states the message says so.
		return &OpError{Kind: "StashConflict", Message: "The stash was applied with conflicts and has been kept."}
	}
	return opErr // an already-classified error (StashIndexConflict, or anything ClassifyOpError's
	// generic table caught that is not the untracked remap above) passes through unchanged.
}

// runWriteArgvList runs every argv in order under ONE e.Repo.Write acquisition: per-argv Write let another
// window interleave between a paired `stash push` and `switch`. Stops at the first classified failure;
// failedAt is its index, -1 if clean. A cancelled ctx or spawn failure is a real Go error.
func (e *RepoEntry) runWriteArgvList(ctx context.Context, argvList [][]string) (opErr *OpError, failedAt int, err error) {
	failedAt = -1
	err = e.Repo.Write(ctx, func(ctx context.Context) error {
		for i, argv := range argvList {
			res, rerr := gitclient.Run(ctx, e.Repo.Runner(), e.Repo.GitPath(), gitclient.Spec{
				Dir: repoWorkingDir(e.Summary), Args: argv, ReadOnly: false,
				// G8 see runWriteArgv's own identical comment.
				Setsid: true,
			})
			if ctx.Err() != nil || rerr != nil {
				return gitclient.Classify(ctx, argv, res, rerr)
			}
			if res.ExitCode != 0 {
				kind, message := gitops.ClassifyOpError(string(res.Stderr), res.ExitCode)
				opErr = &OpError{Kind: kind, Message: message}
				failedAt = i
				return nil
			}
		}
		return nil
	})
	return opErr, failedAt, err
}

// RunOp executes op.run:
//  0. ctx is already detached from the request by gitrpc.
//  1. opTable[op.Kind] missing gives ErrUnservedOpKind.
//  2. spec.Prepare yields argv; earlyError short-circuits before any write.
//  3. Each argv writes in order via e.Repo.Write (serial across connections); the first classified failure
// stops the rest.
//  4. Always read back head and in-progress state (a conflicting stash pop leaves unmerged paths). A read
// error degrades to the last known head; the write is still reported.
//  5. Return OpResult{ok, error, head, inProgress}.
func (e *RepoEntry) RunOp(ctx context.Context, conn ConnID, connLabel string, op OpRequest) (result OpResult, runErr error) {
	spec, ok := opTable[op.Kind]
	if !ok {
		return OpResult{}, ErrUnservedOpKind{Kind: op.Kind}
	}
	logOp := e.startOp(ctx, op.Kind, connLabel)
	defer func() { finishOpResult(logOp, result, runErr) }()
	ctx = oplog.WithOp(ctx, logOp)

	prep, err := spec.Prepare(ctx, e, op)
	if err != nil {
		return OpResult{}, err
	}

	if prep.earlyError != nil {
		_, inProgress, serr := e.statusAndInProgress(ctx)
		if serr != nil {
			return OpResult{}, serr
		}
		head, herr := e.Head(ctx)
		if herr != nil {
			return OpResult{}, herr
		}
		return OpResult{OK: false, Error: prep.earlyError, Head: head, InProgress: inProgress}, nil
	}

	// Drops the shared caches synchronously once a write has been attempted, on EVERY
	// exit path below (success, a classified failure, a genuine spawn error) — a half-applied write
	// invalidates just as much as a whole one, and the watcher's own debounced signal must not be
	// the only thing that ever notices our own write.
	defer e.invalidateAfterWrite()

	// The whole argvList runs under ONE Repo.Write acquisition — prepareCheckout's own doc
	// comment already claimed this ("there is no window in which the tree is stashed and the switch
	// never happened"), which runWriteArgv's own per-argv Write did not deliver.
	opErr, failedAt, werr := e.runWriteArgvList(ctx, prep.argvList)
	if werr != nil {
		return OpResult{}, werr
	}
	if opErr != nil && failedAt > 0 {
		// An earlier argv already wrote for real: the user must hear it.
		switch {
		case prep.autoStashApplied:
			opErr.Message += e.autoStashFailureNote(ctx)
		case prep.partialNote != "":
			opErr.Message += " " + prep.partialNote
		default:
			opErr.Message += " Earlier steps of this operation were already applied."
		}
	}
	statusResult, inProgress, head, readOK := e.readBackAfterWrite(ctx)
	if readOK && spec.Reclassify != nil {
		// reuses the status read above to let a kind reclassify its own stderr-only result. A nil
		// Reclassify is a no-op by construction.
		opErr = spec.Reclassify(opErr, statusResult, inProgress)
	}

	return OpResult{OK: opErr == nil, Error: opErr, Head: head, InProgress: inProgress}, nil
}

// autoStashFailureNote names the stash a failed switch left behind: the auto-stash's own `stash
// push` (argv 0) already succeeded before the later argv failed. A plain read, safe outside the
// write that already completed.
func (e *RepoEntry) autoStashFailureNote(ctx context.Context) string {
	raw, err := e.runOne(ctx, []string{"rev-parse", "-q", "--verify", "refs/stash"})
	if err != nil {
		return ""
	}
	sha := strings.TrimSpace(string(raw))
	if sha == "" {
		return ""
	}
	short := gitclient.ShortSHA(sha)
	return fmt.Sprintf(" Your local changes were stashed as %s (stash@{0}) before the switch failed — see stash.list.", short)
}

// readBackAfterWrite reads status and head once a write has already landed.
func (e *RepoEntry) readBackAfterWrite(ctx context.Context) (porcelain.StatusResult, *gitpreflight.InProgressOperation, gitclient.HeadState, bool) {
	statusResult, inProgress, err := e.statusAndInProgress(ctx)
	if err != nil {
		slog.Warn("gitsession: read-back after write failed", "scope", "gitsession", "repo", e.Summary.RepoID, "err", err)
		return porcelain.StatusResult{}, nil, e.lastKnownHead(), false
	}
	head, err := e.Head(ctx)
	if err != nil {
		slog.Warn("gitsession: head read-back after write failed", "scope", "gitsession", "repo", e.Summary.RepoID, "err", err)
		return statusResult, inProgress, e.lastKnownHead(), true
	}
	return statusResult, inProgress, head, true
}

func (e *RepoEntry) lastKnownHead() gitclient.HeadState {
	e.headMu.Lock()
	defer e.headMu.Unlock()
	return e.head
}
