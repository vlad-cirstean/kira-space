package gitsession

import (
	"context"
	"errors"
	"fmt"
	"log/slog"
	"strings"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/catfile"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitops"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitpreflight"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/packages/theme/src/i18n"
)

// ErrInvalidOpArg mirrors gitrpc's own validRefArg (review.go): every read-side RPC that lets a
// client-supplied ref/sha/name reach a git argv already runs it through validRefArg first
// (non-empty, no leading "-") before "the one entrance a client-supplied ref name reaches an
// argv" — op.run's own write path never had the same guard, even though its prepare* functions
// below splice OpRequest fields into argv exactly the same way.
// A value beginning with "-" would be read by git as a flag of its own rather
// than the name/rev/sha it is meant to be — many git subcommands scan their WHOLE argv for
// dash-prefixed tokens, not just a leading one, so this applies at every position, not only the
// first.
var ErrInvalidOpArg = errors.New("gitsession: op.run: argument must not be empty or begin with '-'")

// validOpArg is ErrInvalidOpArg's own check, called at each prepare* function's own point of use —
// deliberately not one blanket check in RunOp, since which OpRequest fields matter (and whether a
// given field is even required to be non-empty) is entirely kind-specific, the same reason opTable
// dispatches Prepare per kind at all. A field already independently validated by resolving against
// a real, existing ref (worktreeAdd's Path) needs no separate call here.
func validOpArg(field, value string) error {
	if value == "" || strings.HasPrefix(value, "-") {
		return fmt.Errorf("%w (%s)", ErrInvalidOpArg, field)
	}
	return nil
}

// OpRequest is op.run's own request — the Go decode of @kira/git-ipc's own fifteen-member
// OpRequest union, flattened into one struct (a
// field absent from the wire JSON for a given kind simply decodes to its zero value, which no
// served kind's Prepare function ever reads). Only fields the thirteen kinds opTable serves
// actually need are declared — two of OpRequest's fifteen kinds (tagPush/tagDeleteRemote) are
// unserved and unassigned (G22 §9: blocked on RunOp's own write path having no askpass wiring),
// and their own fields are never decoded here at all, since opTable rejects an unlisted kind
// before any field is read (D5).
type OpRequest struct {
	Kind string `json:"kind"`

	Target              string `json:"target,omitempty"` // checkout, tagCreate
	Mode                string `json:"mode,omitempty"`   // checkout: "switch" | "detach"
	DiscardLocalChanges bool   `json:"discardLocalChanges,omitempty"`
	// AutoStash is the checkout addition: prepend a whole-tree `stash push [-u]` tagged
	// with the CURRENT branch, so the switch cannot be blocked by a dirty tree. Never popped back.
	// Mutually exclusive with DiscardLocalChanges — prepareCheckout refuses both at once
	// rather than guessing which the caller meant.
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

	// Path is worktreeAdd's target path and worktreeRemove's target worktree, both absolute (the
	// client always resolves against basePath/the repo root before sending).
	// Mode/Branch/StartPoint/Force above are ALL reused as-is for the two new kinds:
	// Mode carries worktreeAdd's "existingBranch"|"newBranch"|"detach", Branch its branch name,
	// StartPoint its explicit commit-ish, and Force worktreeRemove's own client-claimed force —
	// though prepareWorktreeRemove never trusts that claim, recomputing it fresh from the
	// server-side preflight verdict instead (the fail-safe-over-fail-open principle).
	Path string `json:"path,omitempty"` // worktreeAdd, worktreeRemove
}

// OpError mirrors @kira/git-ipc's own op.run/undo.run per-op error shape.
type OpError struct {
	Kind    string `json:"kind"`
	Message string `json:"message"`
}

// OpResult mirrors @kira/git-ipc's own OpResult field for field (D5's encoding rule).
type OpResult struct {
	OK         bool                              `json:"ok"`
	Error      *OpError                          `json:"error,omitempty"`
	Undo       *gitpreflight.UndoSlotSnapshot    `json:"undo"`
	Head       gitclient.HeadState               `json:"head"`
	InProgress *gitpreflight.InProgressOperation `json:"inProgress"`
}

// ErrUnservedOpKind is RunOp's answer for an OpRequest.Kind not present in opTable (D5) — two of
// OpRequest's twenty-four kinds (tagPush/tagDeleteRemote) are unserved and unassigned — see G22 §9.
// gitrpc maps this to E_UNKNOWN_METHOD naming the kind — never a stub, never a silent success.
type ErrUnservedOpKind struct{ Kind string }

func (e ErrUnservedOpKind) Error() string {
	return "gitsession: op.run: " + e.Kind + " is not served yet"
}

// prepared is #prepareOp's own return shape (D6's opSpec.Prepare): the argv sequence to write, an
// undo record captured BEFORE any write (nil for a notUndoable kind or a failed best-effort
// capture), and earlyError for a refusal that never reaches a write at all.
type prepared struct {
	argvList   [][]string
	undo       *gitpreflight.UndoRecord
	earlyError *OpError
	// autoStashApplied is prepareCheckout's own signal: true exactly
	// when argvList's own first entry is the auto-stash's `stash push` — RunOp uses it to enrich
	// a later argv's own failure message with "your changes were stashed", rather than leaving
	// that fact silent, once a real stash exists to point to.
	autoStashApplied bool
	// partialNote names what already landed when a later argv fails (failedAt > 0); empty falls
	// back to a generic sentence.
	partialNote string
	// expectRefs names the refs whose post-op tips guard the undo replay (see UndoRecord.ExpectedTips).
	expectRefs []string
}

// opSpec is one opTable entry — the Go stand-in for upstream's TypeScript mapped type
// (UNDO_POLICY): Undo and Prepare live in the SAME struct literal, so there is no second place to
// forget an undo policy when adding an operation. TestOpTable_EveryEntryStatesAnUndoPolicy is what
// stands where `tsc` stood upstream.
type opSpec struct {
	Undo    gitpreflight.UndoPolicy
	Prepare func(ctx context.Context, e *RepoEntry, conn ConnID, connLabel string, op OpRequest) (prepared, error)
	// Reclassify: nil for every kind that does not need it (fourteen of seventeen served kinds).
	// When set, called AFTER the write loop and AFTER the post-write
	// statusAndInProgress read RunOp already performs — reusing that read, not adding a second one
	// — with the raw OpError the stderr-only classification produced (nil on a clean exit), the
	// fresh porcelain.StatusResult, and the fresh *gitpreflight.InProgressOperation (nil when
	// nothing is in progress). An empty cherry-pick is distinguishable from every other clean-tree
	// pick failure ONLY by CHERRY_PICK_HEAD still being set, which lives in the in-progress
	// classification, never in status output. Returns the OpError RunOp should report; a kind with
	// no Reclassify keeps the stderr-only result unchanged.
	Reclassify func(opErr *OpError, status porcelain.StatusResult, inProgress *gitpreflight.InProgressOperation) *OpError
}

// opTable serves thirteen of OpRequest's fifteen kinds — the other two (tagPush/
// tagDeleteRemote) answer ErrUnservedOpKind, never a stub. Labels are ported verbatim from
// undo/slot.ts's own UNDO_POLICY; the five stash kinds (note stashDrop's own Undo:
// undo/slot.ts marks it undoable, not notUndoable like its four stash siblings —
// captureStashDropUndo below is why).
var opTable = map[string]opSpec{
	// checkout: notUndoable, its reason widened to name the auto-stash honestly — an
	// auto-stashed switch leaves a clean tree on the new branch, and the reason text is the one
	// place a user re-discovering this op later (via the undo-slot tooltip's own reason fallback)
	// learns where their work went.
	"checkout": {
		Undo: gitpreflight.UndoPolicy{
			Kind: gitpreflight.NotUndoable,
			Reason: "Switch back to the previous ref to undo this. Auto-stashed changes stay in the stash list, " +
				"tagged with the branch they came from.",
		},
		Prepare: prepareCheckout,
	},
	"branchCreate": {
		Undo:    gitpreflight.UndoPolicy{Kind: gitpreflight.NotUndoable, Reason: "Delete the branch to undo this."},
		Prepare: prepareBranchCreate,
	},
	"branchDelete": {
		Undo:    gitpreflight.UndoPolicy{Kind: gitpreflight.Undoable},
		Prepare: prepareBranchDelete,
	},
	"branchRename": {
		Undo:    gitpreflight.UndoPolicy{Kind: gitpreflight.NotUndoable, Reason: "Rename it back to undo this."},
		Prepare: prepareBranchRename,
	},
	"tagCreate": {
		Undo:    gitpreflight.UndoPolicy{Kind: gitpreflight.NotUndoable, Reason: "Delete the tag to undo this."},
		Prepare: prepareTagCreate,
	},
	"tagDelete": {
		Undo:    gitpreflight.UndoPolicy{Kind: gitpreflight.Undoable},
		Prepare: prepareTagDelete,
	},
	"stashPush": {
		Undo:    gitpreflight.UndoPolicy{Kind: gitpreflight.NotUndoable, Reason: "Pop the stash to undo this."},
		Prepare: prepareStashPush,
	},
	"stashApply": {
		Undo:       gitpreflight.UndoPolicy{Kind: gitpreflight.NotUndoable, Reason: "The stash is still in the list; discard the applied changes to undo this."},
		Prepare:    prepareStashApply,
		Reclassify: reclassifyStashPop,
	},
	"stashPop": {
		Undo:       gitpreflight.UndoPolicy{Kind: gitpreflight.NotUndoable, Reason: "The stash was removed once applied; stash again to undo this."},
		Prepare:    prepareStashPop,
		Reclassify: reclassifyStashPop,
	},
	// stashDrop: undoable, NOT notUndoable like its four stash siblings — undo/slot.ts's own
	// UNDO_POLICY names it so, and StashDialog's own runStashDrop announcement ("undo available
	// until your next operation") already expects a real undo slot. captureStashDropUndo captures
	// the entry's own sha/message immediately before the drop; the replay is `stash store`, which
	// re-inserts it at the top of the stack under the same message.
	"stashDrop": {
		Undo:    gitpreflight.UndoPolicy{Kind: gitpreflight.Undoable},
		Prepare: prepareStashDrop,
	},
	"stashBranch": {
		Undo:    gitpreflight.UndoPolicy{Kind: gitpreflight.NotUndoable, Reason: "Delete the branch and stash again to undo this."},
		Prepare: prepareStashBranch,
	},
	// worktreeAdd: notUndoable (F8/D2) — a created worktree is a fresh directory plus a fresh
	// branch/detached checkout; "undo" would mean deleting a worktree, which is itself
	// worktreeRemove's own destructive, typed-confirmation path, never a one-click silent undo.
	"worktreeAdd": {
		Undo:    gitpreflight.UndoPolicy{Kind: gitpreflight.NotUndoable, Reason: "Remove the worktree to undo this."},
		Prepare: prepareWorktreeAdd,
	},
	// worktreeRemove: notUndoable — a removed worktree's own modified/untracked files are not
	// recoverable by any git argv at all; this is the one kind in the whole
	// opTable whose "undo" would require restoring deleted files from nowhere, so it is never
	// offered even the honest "no undo" framing a ref-only op gets — the typed-confirmation
	// pattern (prepareWorktreeRemove) is what stands in for undo here instead.
	"worktreeRemove": {
		Undo:    gitpreflight.UndoPolicy{Kind: gitpreflight.NotUndoable, Reason: "Removed worktree files cannot be recovered — there is no undo for this."},
		Prepare: prepareWorktreeRemove,
	},
}

// prepareCheckout is checkout's own Prepare, widened by the auto-stash arm: when
// op.AutoStash is set, a whole-tree `stash push [-u]` argv is PREPENDED to the switch argv this
// function already built, so both run in order under RunOp's own single e.Repo.Write acquisition
// (this claim did not hold until runWriteArgvList replaced the old per-argv runWriteArgv loop —
// each argv used to take Repo.Write SEPARATELY, leaving a real window for another write to land
// between the stash and the switch) — there is no window in which the tree is stashed and the
// switch never happened. If the switch still fails after the stash succeeded (a real git-level
// conflict, not a race), RunOp appends the exact stash ref to the error message (autoStashApplied)
// rather than leaving that fact silent. Never pops back — the entry stays in the stash list,
// tagged with the CURRENT branch via git's own reflog-
// subject convention, cross-branch apply is the deliberate, user-initiated recovery path.
func prepareCheckout(ctx context.Context, e *RepoEntry, _ ConnID, _ string, op OpRequest) (prepared, error) {
	// op.Target reaches SwitchArgs/SwitchDetachArgs/SwitchCreateTrackingArgs as a bare argv token
	// below — unresolved (the "sha" fallback in resolveCheckoutTarget) when it does not match a
	// known branch/tag/remote-branch name, so a leading "-" was never screened out on this path
	// the way it is for the read-side RPCs.
	if err := validOpArg("target", op.Target); err != nil {
		return prepared{}, err
	}

	// D3 step 1: refuse both at once, no write at all. Guessing which the user meant would be
	// worse than asking again.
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

	// D3 step 4: derive -u server-side — the common case (tracked-only dirt) does not sweep
	// untracked build output; the untracked-blocked case cannot block without it (F5).
	includeUntracked := false
	for _, d := range dirty {
		if !d.Tracked {
			includeUntracked = true
			break
		}
	}

	// D3 step 5: the message is tagged with the CURRENT branch by git's own reflog-subject
	// convention ("On <currentBranch>: auto-stash: switching to <target>") — resolved.Name is the
	// TARGET this switch is headed to, which is what belongs in the message text itself.
	msg := gitops.AutoStashMessage(resolved.Name)
	stashArgv := gitops.StashPushArgs(&msg, includeUntracked, false, nil)
	return prepared{argvList: [][]string{stashArgv, switchArgv}, autoStashApplied: true}, nil
}

func prepareBranchCreate(_ context.Context, _ *RepoEntry, _ ConnID, _ string, op OpRequest) (prepared, error) {
	// G32 round-3 architecture/security review, finding #4: both reach BranchCreateArgs/
	// BranchCreateAndSwitchArgs as bare argv tokens.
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

// prepareBranchDelete is branchDelete's own Prepare. The undo record is captured FIRST, before
// the delete.
func prepareBranchDelete(ctx context.Context, e *RepoEntry, conn ConnID, connLabel string, op OpRequest) (prepared, error) {
	// G32 round-3 architecture/security review, finding #4: reaches BranchDeleteArgs/
	// BranchRevParseArgs as a bare argv token.
	if err := validOpArg("name", op.Name); err != nil {
		return prepared{}, err
	}
	undo := e.captureBranchDeleteUndo(ctx, conn, connLabel, op.Name)
	return prepared{argvList: [][]string{gitops.BranchDeleteArgs(op.Name, op.Force)}, undo: undo}, nil
}

// prepareBranchRename is branchRename's own Prepare: `git branch -m` moves the whole
// branch.<name>.* config section itself.
func prepareBranchRename(_ context.Context, _ *RepoEntry, _ ConnID, _ string, op OpRequest) (prepared, error) {
	// G32 round-3 architecture/security review, finding #4: both reach BranchRenameArgs as bare
	// argv tokens.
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

func prepareTagCreate(_ context.Context, _ *RepoEntry, _ ConnID, _ string, op OpRequest) (prepared, error) {
	// G32 round-3 architecture/security review, finding #4: both reach TagCreateArgs as bare argv
	// tokens.
	if err := validOpArg("name", op.Name); err != nil {
		return prepared{}, err
	}
	if err := validOpArg("target", op.Target); err != nil {
		return prepared{}, err
	}
	return prepared{argvList: [][]string{gitops.TagCreateArgs(op.Name, op.Target, op.Message, op.Force)}}, nil
}

func prepareTagDelete(ctx context.Context, e *RepoEntry, conn ConnID, connLabel string, op OpRequest) (prepared, error) {
	// G32 round-3 architecture/security review, finding #4: reaches TagDeleteArgs as a bare argv
	// token.
	if err := validOpArg("name", op.Name); err != nil {
		return prepared{}, err
	}
	undo := e.captureTagDeleteUndo(ctx, conn, connLabel, op.Name)
	return prepared{argvList: [][]string{gitops.TagDeleteArgs(op.Name)}, undo: undo}, nil
}

func prepareStashPush(_ context.Context, _ *RepoEntry, _ ConnID, _ string, op OpRequest) (prepared, error) {
	return prepared{argvList: [][]string{gitops.StashPushArgs(op.Message, op.IncludeUntracked, op.KeepIndex, op.Paths)}}, nil
}

func prepareStashApply(_ context.Context, _ *RepoEntry, _ ConnID, _ string, op OpRequest) (prepared, error) {
	// G32 round-3 architecture/security review, finding #4: unlike pop/drop/branch (position-
	// addressed, verified against a fresh rev-parse before writing), apply accepts a raw sha
	// directly (probe 8) — it reaches StashApplyArgs as a bare argv token with no resolution step
	// at all.
	if err := validOpArg("sha", op.Sha); err != nil {
		return prepared{}, err
	}
	return prepared{argvList: [][]string{gitops.StashApplyArgs(op.Sha, op.RestoreIndex)}}, nil
}

// stashPositionMismatch verifies `rev-parse stash@{index} == sha` immediately before a
// position-addressed write (pop/drop/branch — none of the three can address by sha alone),
// per the contract's own "the service verifies... immediately before writing" convention
// (contract.ts:603-604). A non-nil *OpError is an early refusal — no write is ever spawned.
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

func prepareStashPop(ctx context.Context, e *RepoEntry, _ ConnID, _ string, op OpRequest) (prepared, error) {
	mismatch, err := stashPositionMismatch(ctx, e, op.Index, op.Sha)
	if err != nil {
		return prepared{}, err
	}
	if mismatch != nil {
		return prepared{earlyError: mismatch}, nil
	}
	return prepared{argvList: [][]string{gitops.StashPopArgs(op.Index, op.RestoreIndex)}}, nil
}

func prepareStashDrop(ctx context.Context, e *RepoEntry, conn ConnID, connLabel string, op OpRequest) (prepared, error) {
	mismatch, err := stashPositionMismatch(ctx, e, op.Index, op.Sha)
	if err != nil {
		return prepared{}, err
	}
	if mismatch != nil {
		return prepared{earlyError: mismatch}, nil
	}
	undo := e.captureStashDropUndo(ctx, conn, connLabel, op.Sha)
	return prepared{argvList: [][]string{gitops.StashDropArgs(op.Index)}, undo: undo}, nil
}

func prepareStashBranch(ctx context.Context, e *RepoEntry, _ ConnID, _ string, op OpRequest) (prepared, error) {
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

// reclassifyStashPop is stashPop's/stashApply's own Reclassify. A conflicting pop/apply writes
// to stdout and leaves stderr EMPTY — ClassifyOpError's stderr-only path already misclassified
// this as "Unknown"; the post-write status read-back RunOp already fetches is what tells a real
// conflict apart from every other non-zero exit here. The "untracked working tree file" stderr
// pattern is shared with checkout's own blocker, so its generic UntrackedWouldBeOverwritten kind
// is remapped to the stash-specific StashUntrackedCollision here — the one place with the caller
// context (stash pop/apply) ClassifyOpError itself does not have. The third parameter is unused
// here — an empty cherry-pick is the only kind that needs it.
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

func newUndoID() string { return ids.NewID() }

// captureBranchDeleteUndo is undo-capture for a branch delete, captured BEFORE the
// write: the branch's current tip sha plus every branch.<name>.* config line, replayed back in
// order on undo. Best-effort — any failure (a race with something else deleting the branch first)
// yields nil rather than aborting the delete itself.
func (e *RepoEntry) captureBranchDeleteUndo(ctx context.Context, conn ConnID, connLabel, name string) *gitpreflight.UndoRecord {
	res, err := e.runAllowingExit(ctx, gitops.BranchRevParseArgs(name), 0, 1)
	if err != nil || res.ExitCode != 0 {
		return nil
	}
	sha := strings.TrimSpace(string(res.Stdout))
	if sha == "" {
		return nil
	}

	replay := [][]string{gitops.RecreateRefArgs("refs/heads/"+name, sha)}
	if cfgRes, cfgErr := e.runAllowingExit(ctx, gitops.BranchConfigRegexpArgs(name), 0, 1); cfgErr == nil && cfgRes.ExitCode == 0 {
		replay = append(replay, gitops.BranchConfigRestoreArgs(cfgRes.Stdout)...)
	}

	return &gitpreflight.UndoRecord{
		ID: newUndoID(), Label: i18n.T("backend.git.undo.deletedBranch.label", map[string]string{"name": name}), RecoverySha: sha,
		CreatedAt: time.Now().UnixMilli(), Replay: replay,
		OriginConn: string(conn), OriginLabel: connLabel,
	}
}

// captureTagDeleteUndo is undo-capture for a tag delete: reads the ref fresh (never the
// refs cache), immediately before the delete. The replay sha (row.ObjectID) is already the right
// value for either kind without branching on ObjectType: for an annotated tag it is the TAG
// OBJECT's own sha (still resolvable after `tag -d`, which only removes the ref); for a
// lightweight tag it already IS the commit sha, since %(objectname) on a non-annotated tag ref is
// the commit directly.
func (e *RepoEntry) captureTagDeleteUndo(ctx context.Context, conn ConnID, connLabel, name string) *gitpreflight.UndoRecord {
	raw, err := e.runOne(ctx, porcelain.SingleRefArgs("refs/tags/"+name))
	if err != nil {
		return nil
	}
	rows, err := porcelain.ParseRefRows(raw, false)
	if err != nil || len(rows) == 0 {
		return nil
	}
	row := rows[0]

	return &gitpreflight.UndoRecord{
		ID: newUndoID(), Label: i18n.T("backend.git.undo.deletedTag.label", map[string]string{"name": name}), RecoverySha: row.ObjectID,
		CreatedAt:  time.Now().UnixMilli(),
		Replay:     [][]string{gitops.UndoTagArgs(name, row.ObjectID)},
		OriginConn: string(conn), OriginLabel: connLabel,
	}
}

// captureStashDropUndo is undo-capture for a stash drop (undo/slot.ts's own UNDO_POLICY marks
// stashDrop undoable, unlike its four stash siblings): reads the current stash list fresh
// (never the cache — there is none here) immediately before the drop, to capture the entry's own
// message (the drop's own OpRequest carries only sha/index, not message). Best-effort — any
// failure (a race with something else already having dropped it) yields nil rather than aborting
// the drop itself, same convention captureBranchDeleteUndo/captureTagDeleteUndo already use. The
// replay is `stash store -m <message> <sha>` — re-inserts the entry at the top of the stack under
// the same message; it is not guaranteed to land back at the exact same index, the same honest
// limit branchDelete's/tagDelete's own replay carries (a ref recreated by name/tag, not by
// position).
func (e *RepoEntry) captureStashDropUndo(ctx context.Context, conn ConnID, connLabel, sha string) *gitpreflight.UndoRecord {
	entries, err := e.StashList(ctx)
	if err != nil {
		return nil
	}
	var message string
	found := false
	for _, entry := range entries {
		if entry.Sha == sha {
			message = entry.Message
			found = true
			break
		}
	}
	if !found {
		return nil
	}

	return &gitpreflight.UndoRecord{
		ID: newUndoID(), Label: i18n.T("backend.git.undo.droppedStash.label", map[string]string{"message": message}), RecoverySha: sha,
		CreatedAt: time.Now().UnixMilli(), Replay: [][]string{gitops.StashStoreArgs(message, sha)},
		OriginConn: string(conn), OriginLabel: connLabel,
	}
}

// runWriteArgv spawns one write argv through the repo's exclusive write gate. A cancelled ctx or a
// genuine spawn failure comes back as a real Go error (propagated by the caller, never folded into
// an OpResult); a non-zero exit that the process itself completed is classified through
// gitops.ClassifyOpError and returned as *OpError instead — op.run/undo.run's own "a git failure
// is an expected outcome with a rendering" rule.
func (e *RepoEntry) runWriteArgv(ctx context.Context, argv []string) (*OpError, error) {
	opErr, _, err := e.runWriteArgvList(ctx, [][]string{argv})
	return opErr, err
}

// runWriteArgvList runs every argv in argvList, in order, under ONE e.Repo.Write acquisition
// — closes the window a per-argv Write left open for another window's own
// write to interleave between two argvs that are meant to happen as one unit (e.g. the auto-stash
// checkout's own `stash push` immediately followed by `switch` — prepareCheckout's own doc comment
// already claimed this atomicity; it did not hold before this fix). Stops at the first
// classified failure without running the rest; failedAt is that argv's own index, -1 if every argv
// completed cleanly. A cancelled ctx or a genuine spawn failure comes back as a real Go error,
// exactly like runWriteArgv's own single-argv contract.
func (e *RepoEntry) runWriteArgvList(ctx context.Context, argvList [][]string) (opErr *OpError, failedAt int, err error) {
	return e.runGuardedWriteArgvList(ctx, argvList, nil)
}

// runGuardedWriteArgvList is runWriteArgvList with a guard that runs first, inside the same write
// acquisition. A non-nil guard result is returned as opErr with failedAt 0 and no argv runs; a
// replay pinned to nothing at write time (reset --keep) needs its precondition checked here, not
// before the gate.
func (e *RepoEntry) runGuardedWriteArgvList(ctx context.Context, argvList [][]string, guard func(ctx context.Context) (*OpError, error)) (opErr *OpError, failedAt int, err error) {
	failedAt = -1
	err = e.Repo.Write(ctx, func(ctx context.Context) error {
		if guard != nil {
			gerr, err := guard(ctx)
			if err != nil || gerr != nil {
				opErr, failedAt = gerr, 0
				return err
			}
		}
		for i, argv := range argvList {
			res, rerr := gitclient.Run(ctx, e.Repo.Runner(), e.Repo.GitPath(), gitclient.Spec{
				Dir: repoWorkingDir(e.Summary), Args: argv, ReadOnly: false,
				// G8 D6: see runWriteArgv's own identical comment.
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

// RunOp is op.run's own executor, in this exact order:
//  0. ctx is already detached from the request by the caller (gitrpc) — RunOp does not detach
//     it itself, it only ever sees the already-detached one.
//  1. spec, ok := opTable[op.Kind]; !ok -> ErrUnservedOpKind.
//  2. prepared, err := spec.Prepare(...) — argv, and the undo record CAPTURED FIRST, before any
//     write. earlyError short-circuits with no write ever spawned.
//  3. Each argv is written in order through e.Repo.Write (cross-connection serial) — the
//     first classified failure stops the remaining argv (there is at most one entry beyond the
//     first for any kind this phase serves, so this only matters for branchCreate+track).
//  4. Arm the undo slot iff the write succeeded (or an earlier argv already landed) AND
//     opTable[kind].Undo is undoable — consulting the table, not merely whether Prepare happened to
//     build a record, keeps the policy in one place. Armed before the read-back so a read
//     failure never drops the record of a write that landed.
//  5. Read back head + in-progress state, ALWAYS (a conflicting revert fails with Conflict and
//     LEAVES REVERT_HEAD; this is what surfaces it here rather than a watcher tick). A read error
//     degrades to the last known head; the write is still reported.
//  6. Return OpResult{ok, error, undo (attributed for conn), head, inProgress}.
func (e *RepoEntry) RunOp(ctx context.Context, conn ConnID, connLabel string, op OpRequest) (result OpResult, runErr error) {
	spec, ok := opTable[op.Kind]
	if !ok {
		return OpResult{}, ErrUnservedOpKind{Kind: op.Kind}
	}
	logOp := e.startOp(ctx, op.Kind, connLabel)
	defer func() { finishOpResult(logOp, result, runErr) }()
	ctx = oplog.WithOp(ctx, logOp)

	prep, err := spec.Prepare(ctx, e, conn, connLabel, op)
	if err != nil {
		return OpResult{}, err
	}

	if prep.earlyError != nil {
		e.undo.Set(nil)
		_, inProgress, serr := e.statusAndInProgress(ctx)
		if serr != nil {
			return OpResult{}, serr
		}
		head, herr := e.Head(ctx)
		if herr != nil {
			return OpResult{}, herr
		}
		return OpResult{OK: false, Error: prep.earlyError, Undo: nil, Head: head, InProgress: inProgress}, nil
	}

	// Drops the shared caches synchronously once a write has been attempted, on EVERY
	// exit path below (success, a classified failure, a genuine spawn error) — a half-applied write
	// invalidates just as much as a whole one, and the watcher's own debounced signal must not be
	// the only thing that ever notices our own write.
	defer e.invalidateAfterWrite()

	// F9 (P108 Part 16 review), same precedent as runPullOp:576: clear the PRIOR op's undo record
	// before the first write below, not only on this op's own eventual success. A stale record
	// (from before this op even started) would otherwise survive a mid-loop spawn error — argvList's
	// second argv failing after the first already wrote — and its replay is an absolute-ref write
	// that assumes nothing has moved since it was captured, exactly what this op's own first argv
	// just did. e.undo.Set(record) below still runs this op's own record once it actually succeeds.
	e.undo.Set(nil)

	// The whole argvList runs under ONE Repo.Write acquisition —
	// prepareCheckout's own doc comment already claimed this ("there is no window in which the
	// tree is stashed and the switch never happened"), which runWriteArgv's own per-argv Write
	// did not deliver.
	opErr, failedAt, werr := e.runWriteArgvList(ctx, prep.argvList)
	if werr != nil {
		return OpResult{}, werr
	}
	if opErr != nil && failedAt > 0 {
		// An earlier argv already wrote for real: the user must hear it, and the prepared undo
		// record (captured before any write) still restores it.
		switch {
		case prep.autoStashApplied:
			opErr.Message += e.autoStashFailureNote(ctx)
		case prep.partialNote != "":
			opErr.Message += " " + prep.partialNote
		default:
			opErr.Message += " Earlier steps of this operation were already applied."
		}
	}
	undoable := spec.Undo.Kind == gitpreflight.Undoable && prep.undo != nil
	// Set before the read-back: a read failure must never drop the record of a write that landed.
	armed := undoable && (opErr == nil || failedAt > 0)
	if armed && len(prep.expectRefs) > 0 {
		// An unguarded absolute-position replay could drop commits made outside the app, so a
		// record that cannot be pinned is not armed.
		if err := e.stampExpectedTips(ctx, prep.undo, prep.expectRefs); err != nil {
			slog.Warn("gitsession: pin undo tips failed; undo withheld", "scope", "gitsession", "repo", e.Summary.RepoID, "err", err)
			armed = false
		}
	}
	if armed {
		e.undo.Set(prep.undo)
	}
	statusResult, inProgress, head, readOK := e.readBackAfterWrite(ctx)
	if readOK && spec.Reclassify != nil {
		// D6: reuses the status read above to let a kind reclassify its own stderr-only result. A
		// nil Reclassify is a no-op by construction.
		opErr = spec.Reclassify(opErr, statusResult, inProgress)
	}
	succeeded := opErr == nil
	if armed && !succeeded && failedAt == 0 {
		e.undo.Set(nil)
	}

	var undoSnapshot *gitpreflight.UndoSlotSnapshot
	if armed {
		snap := prep.undo.SnapshotFor(string(conn))
		undoSnapshot = &snap
	}

	return OpResult{OK: succeeded, Error: opErr, Undo: undoSnapshot, Head: head, InProgress: inProgress}, nil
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

// readBackAfterWrite reads status and head once a write has already landed. A read error is
// logged and degrades to the last known head and nil in-progress state (ok false): the write
// happened, so the caller still reports it rather than answering a Go error.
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

// UndoPeek is undo.peek's own query — the current slot, attributed for conn (D7's SnapshotFor), or
// nil. Never mutates the slot.
func (e *RepoEntry) UndoPeek(conn ConnID) *gitpreflight.UndoSlotSnapshot {
	record := e.undo.Peek()
	if record == nil {
		return nil
	}
	snap := record.SnapshotFor(string(conn))
	return &snap
}

// stampExpectedTips records where refs sit now (right after the write) on record, pinning its
// replay to that state.
func (e *RepoEntry) stampExpectedTips(ctx context.Context, record *gitpreflight.UndoRecord, refs []string) error {
	tips, err := e.resolveTips(ctx, refs)
	if err != nil {
		return err
	}
	record.ExpectTips(tips)
	return nil
}

func (e *RepoEntry) resolveTips(ctx context.Context, refs []string) (map[string]string, error) {
	tips := make(map[string]string, len(refs))
	for _, ref := range refs {
		raw, err := e.runOne(ctx, []string{"rev-parse", "--verify", "--end-of-options", ref})
		if err != nil {
			return nil, err
		}
		tips[ref] = strings.TrimSpace(string(raw))
	}
	return tips, nil
}

// tipsMoved reports whether any ref in want no longer sits at its recorded tip. It runs inside
// Repo.Write's callback, so it spawns directly: Repo.Read would wait on the write it sits in.
func (e *RepoEntry) tipsMoved(ctx context.Context, want map[string]string) (bool, error) {
	for ref, sha := range want {
		argv := []string{"rev-parse", "--verify", "-q", "--end-of-options", ref}
		res, err := gitclient.Run(ctx, e.Repo.Runner(), e.Repo.GitPath(), gitclient.Spec{
			Dir: repoWorkingDir(e.Summary), Args: argv, ReadOnly: true, OKExits: []int{1},
		})
		if err != nil {
			return false, gitclient.Classify(ctx, argv, res, err)
		}
		if res.ExitCode != 0 && res.ExitCode != 1 {
			return false, gitclient.Classify(ctx, argv, res, nil)
		}
		if res.ExitCode != 0 || strings.TrimSpace(string(res.Stdout)) != sha {
			return true, nil
		}
	}
	return false, nil
}

// UndoRun is undo.run's own executor. It validates first — the record is only Taken (so a replayed
// undo cannot be replayed twice, and a stale/already-superseded id answers NotFound) once the
// recovery sha still exists (the "so the user can recover manually even after the slot is
// cleared" only holds if a stale sha is refused rather than replayed against something else) and
// no ref the op moved has moved again. A transient check error therefore leaves the record armed.
// The replay then runs as one write list, the same read-back/error-mapping shape as RunOp.
func (e *RepoEntry) UndoRun(ctx context.Context, connLabel, id string) (result OpResult, runErr error) {
	logOp := e.startOp(ctx, "undo", connLabel)
	defer func() { finishOpResult(logOp, result, runErr) }()
	ctx = oplog.WithOp(ctx, logOp)

	record := e.undo.Peek()
	if record == nil || record.ID != id {
		return e.undoRunFailure(ctx, "NotFound", "This undo is no longer available.")
	}

	session := e.CatFile()
	if session == nil {
		return OpResult{}, ErrRepoTornDown
	}
	if _, err := session.Check(ctx, record.RecoverySha+"^{commit}"); err != nil {
		if errors.Is(err, catfile.ErrMissing) {
			short := gitclient.ShortSHA(record.RecoverySha)
			return e.undoRunFailure(ctx, "NotFound", fmt.Sprintf("The recovered commit %s no longer exists.", short))
		}
		return OpResult{}, err
	}
	// G30 round-1 functional-correctness review, finding #5: RunOp drops the shared caches on
	// EVERY write it attempts (D7's own defer, above) specifically because "the watcher's own
	// debounced signal must not be the only thing that ever notices our own write" — UndoRun IS
	// one of those writes (update-ref, reset --keep, switch, config --local, depending on what is
	// being undone) and had no equivalent defer, so an undo's own effect stayed invisible in
	// e.refs/e.detail/e.diff/e.rangeCount/e.stack until the watcher's debounce caught up — or
	// indefinitely, if the watch itself was lost (entry.go's own documented reason this
	// second-line-of-defence exists at all).
	defer e.invalidateAfterWrite()

	// Checked and Taken inside the write that replays: a ref moved by another window between an
	// earlier check and the gate would otherwise be reset past. A transient check error leaves the
	// record armed.
	guard := func(ctx context.Context) (*OpError, error) {
		moved, err := e.tipsMoved(ctx, record.ExpectedTips)
		if err != nil {
			return nil, err
		}
		if moved {
			return &OpError{Kind: "Unknown", Message: "The repository changed since this operation, so the undo was refused."}, nil
		}
		if e.undo.Take(id) == nil {
			return &OpError{Kind: "NotFound", Message: "This undo is no longer available."}, nil
		}
		return nil, nil
	}
	opErr, _, werr := e.runGuardedWriteArgvList(ctx, record.Replay, guard)
	if werr != nil {
		return OpResult{}, werr
	}
	// A one-argv replay git refused (reset --keep over a colliding edit) changed nothing: keep the
	// undo armed so it works again once the user clears the collision.
	if opErr != nil && len(record.Replay) == 1 && e.undo.Peek() == nil && opErr.Kind != "NotFound" {
		e.undo.Set(record)
	}
	_, inProgress, head, _ := e.readBackAfterWrite(ctx)

	return OpResult{OK: opErr == nil, Error: opErr, Undo: nil, Head: head, InProgress: inProgress}, nil
}

func (e *RepoEntry) undoRunFailure(ctx context.Context, kind, message string) (OpResult, error) {
	_, inProgress, serr := e.statusAndInProgress(ctx)
	if serr != nil {
		return OpResult{}, serr
	}
	head, herr := e.Head(ctx)
	if herr != nil {
		return OpResult{}, herr
	}
	return OpResult{OK: false, Error: &OpError{Kind: kind, Message: message}, Undo: nil, Head: head, InProgress: inProgress}, nil
}
