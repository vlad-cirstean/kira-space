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

// ErrInvalidOpArg rejects a client ref/sha/name that is empty or starts with "-": prepare* splice fields
// into argv, where git would read a leading "-" as a flag.
var ErrInvalidOpArg = errors.New("gitsession: op.run: argument must not be empty or begin with '-'")

// validOpArg runs in each prepare* function, not once in RunOp: which OpRequest fields matter, and whether
// they may be empty, is kind-specific (the reason opTable dispatches Prepare per kind).
func validOpArg(field, value string) error {
	if value == "" || strings.HasPrefix(value, "-") {
		return fmt.Errorf("%w (%s)", ErrInvalidOpArg, field)
	}
	return nil
}

// OpRequest decodes @kira/git-ipc's OpRequest union into one struct; only the thirteen served kinds' fields
// are declared. opTable rejects unlisted kinds (tagPush, tagDeleteRemote) before any field is read.
type OpRequest struct {
	Kind string `json:"kind"`

	Target              string `json:"target,omitempty"` // checkout, tagCreate
	Mode                string `json:"mode,omitempty"`   // checkout: "switch" | "detach"
	DiscardLocalChanges bool   `json:"discardLocalChanges,omitempty"`
	// AutoStash (checkout) prepends a whole-tree `stash push [-u]` tagged with the current branch, so a dirty
	// tree cannot block the switch. Never popped back.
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

	// The five stash kinds' fields; Message is reused from tagCreate.
	IncludeUntracked bool     `json:"includeUntracked,omitempty"` // stashPush
	KeepIndex        bool     `json:"keepIndex,omitempty"`        // stashPush
	Paths            []string `json:"paths,omitempty"`            // stashPush
	Sha              string   `json:"sha,omitempty"`              // stashApply/stashPop/stashDrop/stashBranch
	Index            int      `json:"index,omitempty"`            // stashPop/stashDrop/stashBranch
	RestoreIndex     bool     `json:"restoreIndex,omitempty"`     // stashApply/stashPop
	Branch           string   `json:"branch,omitempty"`           // stashBranch

	// ConfirmToken is worktreeRemove's typed confirmation (the worktree's basename), re-checked host-side
	// against a fresh recompute. A pointer, matching the wire's `string | undefined`.
	ConfirmToken *string `json:"confirmToken,omitempty"` // worktreeRemove

	// Path is worktreeAdd's target and worktreeRemove's worktree, absolute. Mode, Branch, StartPoint, Force are
	// reused (Mode: existingBranch|newBranch|detach); worktreeRemove recomputes Force from the preflight verdict.
	Path string `json:"path,omitempty"` // worktreeAdd, worktreeRemove
}

// OpError mirrors @kira/git-ipc's op.run per-op error shape.
type OpError struct {
	Kind    string `json:"kind"`
	Message string `json:"message"`
}

// OpResult mirrors @kira/git-ipc's OpResult field for field.
type OpResult struct {
	OK         bool                              `json:"ok"`
	Error      *OpError                          `json:"error,omitempty"`
	Head       gitclient.HeadState               `json:"head"`
	InProgress *gitpreflight.InProgressOperation `json:"inProgress"`
}

// ErrUnservedOpKind is RunOp's answer for a Kind absent from opTable (tagPush and tagDeleteRemote are
// unserved); gitrpc maps it to E_UNKNOWN_METHOD naming the kind. Never a stub or silent success.
type ErrUnservedOpKind struct{ Kind string }

func (e ErrUnservedOpKind) Error() string {
	return "gitsession: op.run: " + e.Kind + " is not served yet"
}

// prepared is opSpec.Prepare's result: the argv sequence to write, and earlyError for a refusal that never
// reaches a write.
type prepared struct {
	argvList   [][]string
	earlyError *OpError
	// autoStashApplied is true exactly when argvList[0] is the auto-stash's `stash push`; RunOp then enriches
	// a later argv's failure message with "your changes were stashed".
	autoStashApplied bool
	// partialNote names what landed when a later argv fails (failedAt > 0); empty means a generic sentence.
	partialNote string
}

type opSpec struct {
	Prepare    func(ctx context.Context, e *RepoEntry, op OpRequest) (prepared, error)
	Reclassify func(opErr *OpError, status porcelain.StatusResult, inProgress *gitpreflight.InProgressOperation) *OpError
}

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

// prepareCheckout with AutoStash prepends a whole-tree `stash push [-u]` to the switch, both under RunOp's
// one Repo.Write (no stashed-but-unswitched window). A failed switch appends the stash ref to the error; never pops back.
func prepareCheckout(ctx context.Context, e *RepoEntry, op OpRequest) (prepared, error) {
	// op.Target reaches Switch*Args as a bare argv token, and resolveCheckoutTarget's "sha" fallback leaves an
	// unknown name unresolved, so a leading "-" must be screened here.
	if err := validOpArg("target", op.Target); err != nil {
		return prepared{}, err
	}

	// step 1: refuse both at once, no write; guessing which the user meant is worse than asking again.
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

	// Re-check in-progress host-side before any argv: `stash push` during a conflicted merge exits non-zero with
	// empty stderr, which ClassifyOpError would call Unknown. A preflight is advice, not a lock.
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

	// Recompute dirtiness from this status read, never the client's claim: a stale preflight could stash a clean
	// tree (`stash push` prints "No local changes to save" and creates no entry). Nothing dirty omits the stash argv.
	dirty := gitpreflight.DirtyPaths(statusResult)
	if len(dirty) == 0 {
		return prepared{argvList: [][]string{switchArgv}}, nil
	}

	// step 4: derive -u server-side: tracked-only dirt skips untracked build output; untracked-blocked cases need it.
	includeUntracked := false
	for _, d := range dirty {
		if !d.Tracked {
			includeUntracked = true
			break
		}
	}

	// step 5: tag the message with the current branch per git's reflog-subject convention ("On <currentBranch>:
	// auto-stash: switching to <target>"); resolved.Name is the target, which belongs in the message text.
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

func prepareBranchDelete(ctx context.Context, e *RepoEntry, op OpRequest) (prepared, error) {
	if err := validOpArg("name", op.Name); err != nil {
		return prepared{}, err
	}
	return prepared{argvList: [][]string{gitops.BranchDeleteArgs(op.Name, op.Force)}}, nil
}

// prepareBranchRename: `git branch -m` moves the whole branch.<name>.* config section itself.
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

// stashPositionMismatch verifies `rev-parse stash@{index} == sha` right before a position-addressed write
// (pop/drop/branch cannot address by sha), per the contract's "verify immediately before writing" convention.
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
	// op.Branch reaches StashBranchArgs as a bare argv token; the stash is addressed by position, verified by
	// stashPositionMismatch, never by op.Sha.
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
// ClassifyOpError said "Unknown"; the post-write status read finds the real conflict.
func reclassifyStashPop(opErr *OpError, status porcelain.StatusResult, _ *gitpreflight.InProgressOperation) *OpError {
	if opErr == nil {
		return nil
	}
	if opErr.Kind == "UntrackedWouldBeOverwritten" {
		return &OpError{Kind: "StashUntrackedCollision", Message: opErr.Message}
	}
	if len(gitpreflight.UnmergedPaths(status)) > 0 {
		// The stash is always kept on a conflicting pop/apply, never a second write or a drop (the contract's
		// OpErrorKind doc says so).
		return &OpError{Kind: "StashConflict", Message: "The stash was applied with conflicts and has been kept."}
	}
	return opErr // already classified (StashIndexConflict, or a generic-table hit): passes through unchanged
}

// runWriteArgvList runs the argv list under one Repo.Write: per-argv Write let another window slip between a
// paired `stash push` and `switch`. Stops at the first classified failure (failedAt, -1 if clean); ctx cancel or spawn failure is a Go error.
func (e *RepoEntry) runWriteArgvList(ctx context.Context, argvList [][]string) (opErr *OpError, failedAt int, err error) {
	failedAt = -1
	err = e.Repo.Write(ctx, func(ctx context.Context) error {
		for i, argv := range argvList {
			res, rerr := gitclient.Run(ctx, e.Repo.Runner(), e.Repo.GitPath(), gitclient.Spec{
				Dir: repoWorkingDir(e.Summary), Args: argv, ReadOnly: false,
				// Setsid: no controlling terminal, so a signing prompt or merge driver cannot hang
				// Write.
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

// RunOp: opTable lookup (ErrUnservedOpKind), Prepare yields argv (earlyError short-circuits), each argv
// writes in order via e.Repo.Write and the first classified failure stops the rest, then always read back
// head and in-progress state (a conflicting stash pop leaves unmerged paths; a read error degrades to the
// last head). ctx is already detached by gitrpc.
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

	// Drop the shared caches synchronously once a write was attempted, on every exit path: a half-applied
	// write invalidates as much as a whole one, and the watcher's debounce must not be the only signal.
	defer e.invalidateAfterWrite()

	// The whole argvList runs under one Repo.Write: no window where the tree is stashed and the switch never ran.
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
		// Reuses the status read above so a kind can reclassify its stderr-only result; nil Reclassify is a no-op.
		opErr = spec.Reclassify(opErr, statusResult, inProgress)
	}

	return OpResult{OK: opErr == nil, Error: opErr, Head: head, InProgress: inProgress}, nil
}

// autoStashFailureNote names the stash a failed switch left behind: argv 0's `stash push` already
// succeeded. A plain read, safe outside the completed write.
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
