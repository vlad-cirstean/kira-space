// Package gitpreflight is the pure pre-flight engine: in-progress classifier, status folds and
// checkout classifier, with no process or filesystem access.
package gitpreflight

import "github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"

// InProgressKind mirrors @kira/git-ipc's InProgressKind union.
type InProgressKind string

const (
	InProgressMerge        InProgressKind = "merge"
	InProgressCherryPick   InProgressKind = "cherryPick"
	InProgressRevert       InProgressKind = "revert"
	InProgressRebase       InProgressKind = "rebase"
	InProgressBisect       InProgressKind = "bisect"
	InProgressUnmergedOnly InProgressKind = "unmergedOnly"
)

// InProgressOperation mirrors @kira/git-ipc's InProgressOperation; an absent optional field is
// omitted, never null.
type InProgressOperation struct {
	Kind InProgressKind `json:"kind"`
	// OtherSha: MERGE_HEAD/CHERRY_PICK_HEAD/REVERT_HEAD's content, or rebase's own "onto".
	OtherSha *string `json:"otherSha,omitempty"`
	// HeadName: rebase only — rebase-merge/head-name's content, e.g. "refs/heads/side".
	HeadName        *string  `json:"headName,omitempty"`
	ConflictedPaths []string `json:"conflictedPaths"`
	// CanContinue is true where `git <op> --continue` exists: not for bisect or unmergedOnly.
	CanContinue bool `json:"canContinue"`
	CanAbort    bool `json:"canAbort"`
	// IsSequence: .git/sequencer/ exists, a multi-commit revert or cherry-pick mid-run, where
	// --abort is all-or-nothing.
	IsSequence bool `json:"isSequence"`
	// UnmergedCount: Continue is enabled only at 0; kept apart from len(ConflictedPaths) so a host
	// capping the path list cannot enable it.
	UnmergedCount int `json:"unmergedCount"`
	// CanSkip: true for cherryPick, revert and rebase; the hint names `git rebase --skip`.
	CanSkip bool `json:"canSkip"`
}

// InProgressStateFiles is what gitops.ReadInProgressStateFiles reads off the per-worktree gitDir; a
// missing file is zero.
type InProgressStateFiles struct {
	MergeHead      *string
	CherryPickHead *string
	RevertHead     *string
	BisectLog      bool
	RebaseMergeDir bool
	RebaseApplyDir bool
	// RebaseApplyApplying is rebase-apply/applying's presence: a plain `git am`, not an
	// apply-backend rebase.
	RebaseApplyApplying bool
	RebaseHeadName      *string
	RebaseOnto          *string
	SequencerDir        bool
	// SequencerTodoKind is read from sequencer/todo's first command when SequencerDir is set but no
	// *_HEAD file is left.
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
		CanSkip: kind == InProgressCherryPick || kind == InProgressRevert || kind == InProgressRebase,
	}
}

// ClassifyInProgress precedence: rebase first (a conflicted rebase leaves sequencer files), then
// merge, cherry-pick, revert, bisect, then a bare unmerged-paths fallback; AUTO_MERGE lingers after
// an aborted cherry-pick, so is no input.
func ClassifyInProgress(files InProgressStateFiles, unmergedPaths []string) *InProgressOperation {
	if files.RebaseMergeDir || files.RebaseApplyDir {
		if files.RebaseApplyDir && files.RebaseApplyApplying {
			// rebase-apply/ with an "applying" marker is a plain `git am`: report-only, every Can*
			// false, reusing InProgressRebase to keep the wire contract.
			op := operationOf(InProgressRebase, inProgressInput{
				otherSha: files.RebaseOnto, headName: files.RebaseHeadName,
				canContinue: false, canAbort: false, isSequence: files.SequencerDir, unmergedPaths: unmergedPaths,
			})
			op.CanSkip = false // operationOf defaults CanSkip true for rebase; not here.
			return op
		}
		return operationOf(InProgressRebase, inProgressInput{
			otherSha: files.RebaseOnto, headName: files.RebaseHeadName,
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
		// No *_HEAD file is left but the sequencer is mid-run; `git status` and `--continue` still
		// see it.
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

// kindLabel names an in-progress operation for the banner and every gated control's disabled
// tooltip.
var kindLabel = map[InProgressKind]string{
	InProgressMerge:        "Merging",
	InProgressCherryPick:   "Cherry-picking",
	InProgressRevert:       "Reverting",
	InProgressRebase:       "Rebasing",
	InProgressBisect:       "Bisecting",
	InProgressUnmergedOnly: "Unresolved conflict",
}

// DescribeInProgress names an in-progress operation in the user's terms.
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
