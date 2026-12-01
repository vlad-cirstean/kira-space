// Package gitpreflight is the pure, server-side half of the pre-flight engine — built with
// exactly what the RPCs read: the in-progress classifier, the status folds,
// the checkout and revert classifiers, and the undo slot. Later phases each extend this package
// with one file of their own; nothing here is a stub for a classifier a later phase owns.
//
// Nothing in this package spawns a process or touches the filesystem — every classifier is a pure
// function over plain data, which is what makes the densest logic (the checkout/revert
// matrices, the in-progress precedence table) testable with no repository at all.
package gitpreflight

import "github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"

// InProgressKind mirrors @kira/git-ipc's own InProgressKind union verbatim.
type InProgressKind string

const (
	InProgressMerge        InProgressKind = "merge"
	InProgressCherryPick   InProgressKind = "cherryPick"
	InProgressRevert       InProgressKind = "revert"
	InProgressRebase       InProgressKind = "rebase"
	InProgressBisect       InProgressKind = "bisect"
	InProgressUnmergedOnly InProgressKind = "unmergedOnly"
)

// InProgressOperation mirrors @kira/git-ipc's own InProgressOperation field for field (D5's
// encoding rule: an absent optional field is omitted, never present-and-null).
type InProgressOperation struct {
	Kind InProgressKind `json:"kind"`
	// OtherSha: MERGE_HEAD/CHERRY_PICK_HEAD/REVERT_HEAD's content, or rebase's own "onto".
	OtherSha *string `json:"otherSha,omitempty"`
	// HeadName: rebase only — rebase-merge/head-name's content, e.g. "refs/heads/side".
	HeadName        *string  `json:"headName,omitempty"`
	ConflictedPaths []string `json:"conflictedPaths"`
	// CanContinue is true only where `git <op> --continue` exists — false only for bisect (nothing
	// to continue) and unmergedOnly (no state file to advance).
	CanContinue bool `json:"canContinue"`
	CanAbort    bool `json:"canAbort"`
	// IsSequence: .git/sequencer/ present — a multi-commit revert or cherry-pick mid-run, where
	// --abort is what delivers §7.10's all-or-nothing.
	IsSequence bool `json:"isSequence"`
	// UnmergedCount: Continue is *enabled* only when this is 0 — kept separate from
	// len(ConflictedPaths) so a host that caps the path list can never accidentally enable it.
	UnmergedCount int `json:"unmergedCount"`
	// CanSkip: true for cherryPick and revert (the two sequencer operations git gives a --skip)
	// and rebase too — the hint line names `git rebase --skip` verbatim, and an already-applied
	// commit inside a stack is exactly when it is wanted (the automatic same-patch drop covers only
	// the patch-identical case).
	CanSkip bool `json:"canSkip"`
}

// InProgressStateFiles is what gitops.ReadInProgressStateFiles reads off the per-worktree gitDir
// (D9) — deliberately plain data, so ClassifyInProgress needs no filesystem to test. A missing
// file is the zero value, never an error.
type InProgressStateFiles struct {
	MergeHead      *string
	CherryPickHead *string
	RevertHead     *string
	BisectLog      bool
	RebaseMergeDir bool
	RebaseApplyDir bool
	// RebaseApplyApplying is rebase-apply/applying's own presence (F3) — git's own marker (mirrored
	// from wt-status.c) distinguishing a plain `git am` (present) from an apply-backend `git rebase`
	// (absent), both of which use the SAME rebase-apply/ directory.
	RebaseApplyApplying bool
	RebaseHeadName      *string
	RebaseOnto          *string
	SequencerDir        bool
	// SequencerTodoKind is the re-derived kind: when SequencerDir is set but every *_HEAD file
	// is already gone (a paused multi-commit revert/cherry-pick whose current commit was finished
	// with a plain `git commit` instead of `--continue`), git's own sequencer state machine is
	// still mid-run — this is InProgressRevert or InProgressCherryPick, read from sequencer/todo's
	// first pending command (gitops.ReadInProgressStateFiles), the same source git's own
	// wt-status.c consults for exactly this state. "" when SequencerDir is unset, or its todo does
	// not name either.
	SequencerTodoKind InProgressKind
}

type inProgressInput struct {
	otherSha      *string
	headName      *string
	canContinue   bool
	canAbort      bool
	isSequence    bool
	unmergedPaths []string
}

func operationOf(kind InProgressKind, in inProgressInput) *InProgressOperation {
	paths := in.unmergedPaths
	if paths == nil {
		paths = []string{}
	}
	return &InProgressOperation{
		Kind: kind, OtherSha: in.otherSha, HeadName: in.headName,
		ConflictedPaths: paths, CanContinue: in.canContinue, CanAbort: in.canAbort,
		IsSequence: in.isSequence, UnmergedCount: len(paths),
		// G26 D12: rebase joins cherryPick/revert in offering Skip.
		CanSkip: kind == InProgressCherryPick || kind == InProgressRevert || kind == InProgressRebase,
	}
}

// ClassifyInProgress implements the precedence table exactly, ported from
// model/operation.ts's own classifyInProgress: rebase shadows everything else (a rebase stopped
// on a conflict also leaves the sequencer files a cherry-pick would), then merge, cherry-pick,
// revert, bisect, and finally a bare "unmerged paths with none of the six state files present"
// fallback (a resolved-then-reset state, or `git checkout -m`). AUTO_MERGE is deliberately not an
// input — upstream's probe found it left behind after an aborted cherry-pick, a stale artefact
// rather than a state signal.
func ClassifyInProgress(files InProgressStateFiles, unmergedPaths []string) *InProgressOperation {
	if files.RebaseMergeDir || files.RebaseApplyDir {
		if files.RebaseApplyDir && files.RebaseApplyApplying {
			// rebase-apply/ with an "applying" marker is a plain `git am`, not a rebase at all
			// — `rebase --continue`/`--abort`/`--skip` all refuse outright ("It looks like 'git am'
			// is in progress. Cannot rebase."). Report-only: every Can* flag false. A dedicated
			// `am` InProgressKind would be a git-ipc wire-contract change
			// (not yet reviewed) — out of scope here,
			// so this reuses InProgressRebase's own kind with
			// every action gated off rather than widening the union.
			op := operationOf(InProgressRebase, inProgressInput{
				otherSha: files.RebaseOnto, headName: files.RebaseHeadName,
				canContinue: false, canAbort: false, isSequence: files.SequencerDir, unmergedPaths: unmergedPaths,
			})
			op.CanSkip = false // operationOf's own kind-based default is true for rebase; not here.
			return op
		}
		return operationOf(InProgressRebase, inProgressInput{
			otherSha: files.RebaseOnto, headName: files.RebaseHeadName,
			// G26 D12: canContinue true — see CanContinue's own doc comment above.
			canContinue: true, canAbort: true, isSequence: files.SequencerDir, unmergedPaths: unmergedPaths,
		})
	}
	if files.MergeHead != nil {
		return operationOf(InProgressMerge, inProgressInput{
			otherSha: files.MergeHead, canContinue: true, canAbort: true,
			isSequence: files.SequencerDir, unmergedPaths: unmergedPaths,
		})
	}
	if files.CherryPickHead != nil {
		return operationOf(InProgressCherryPick, inProgressInput{
			otherSha: files.CherryPickHead, canContinue: true, canAbort: true,
			isSequence: files.SequencerDir, unmergedPaths: unmergedPaths,
		})
	}
	if files.RevertHead != nil {
		return operationOf(InProgressRevert, inProgressInput{
			otherSha: files.RevertHead, canContinue: true, canAbort: true,
			isSequence: files.SequencerDir, unmergedPaths: unmergedPaths,
		})
	}
	if files.SequencerDir && files.SequencerTodoKind != "" {
		// F2: no *_HEAD file is left (the paused commit was finished with a plain `git commit`
		// instead of `--continue`), but git's own sequencer state machine is still mid-run —
		// `git status`/`--continue` both still see it. SequencerTodoKind names which one.
		return operationOf(files.SequencerTodoKind, inProgressInput{
			canContinue: true, canAbort: true, isSequence: true, unmergedPaths: unmergedPaths,
		})
	}
	if files.BisectLog {
		return operationOf(InProgressBisect, inProgressInput{
			canContinue: false, canAbort: true, isSequence: files.SequencerDir, unmergedPaths: unmergedPaths,
		})
	}
	if len(unmergedPaths) > 0 {
		return operationOf(InProgressUnmergedOnly, inProgressInput{
			canContinue: false, canAbort: false, isSequence: files.SequencerDir, unmergedPaths: unmergedPaths,
		})
	}
	return nil
}

// KindLabel is the one sentence naming an in-progress operation in the user's own terms — shared
// by the banner and every gated control's disabled tooltip (§7.11), ported from
// describeInProgress's own KIND_LABEL table.
var kindLabel = map[InProgressKind]string{
	InProgressMerge:        "Merging",
	InProgressCherryPick:   "Cherry-picking",
	InProgressRevert:       "Reverting",
	InProgressRebase:       "Rebasing",
	InProgressBisect:       "Bisecting",
	InProgressUnmergedOnly: "Unresolved conflict",
}

// DescribeInProgress mirrors upstream's describeInProgress verbatim — used by gitsession's own
// opContinue/opAbort/opSkip early-error messages (D5's op table).
func DescribeInProgress(op *InProgressOperation) string {
	if op.Kind == InProgressRebase {
		branch := ""
		if op.HeadName != nil {
			branch = *op.HeadName
			const prefix = "refs/heads/"
			if len(branch) >= len(prefix) && branch[:len(prefix)] == prefix {
				branch = branch[len(prefix):]
			}
		}
		if branch != "" {
			return "Rebasing " + branch
		}
		return "Rebasing"
	}
	if op.Kind == InProgressUnmergedOnly {
		return "Unresolved conflict"
	}
	shortSha := ""
	if op.OtherSha != nil && len(*op.OtherSha) > 0 {
		shortSha = " `" + gitclient.ShortSHA(*op.OtherSha) + "`"
	}
	return kindLabel[op.Kind] + shortSha
}
