// Package gitpreflight is the pure pre-flight engine: the in-progress classifier, status folds and checkout classifier. Nothing spawns a
// process or touches the filesystem, so checkout/revert matrices and in-progress precedence test without a repository.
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

// InProgressOperation mirrors @kira/git-ipc's InProgressOperation field for field (an absent optional field is omitted, never null).
type InProgressOperation struct {
	Kind InProgressKind `json:"kind"`
	// OtherSha: MERGE_HEAD/CHERRY_PICK_HEAD/REVERT_HEAD's content, or rebase's own "onto".
	OtherSha *string `json:"otherSha,omitempty"`
	// HeadName: rebase only — rebase-merge/head-name's content, e.g. "refs/heads/side".
	HeadName        *string  `json:"headName,omitempty"`
	ConflictedPaths []string `json:"conflictedPaths"`
	// CanContinue is true where `git <op> --continue` exists: false only for bisect and unmergedOnly (no state file to advance).
	CanContinue bool `json:"canContinue"`
	CanAbort    bool `json:"canAbort"`
	// IsSequence: .git/sequencer/ is present, a multi-commit revert or cherry-pick mid-run, where --abort gives all-or-nothing.
	IsSequence bool `json:"isSequence"`
	// UnmergedCount: Continue is enabled only at 0; kept apart from len(ConflictedPaths) so a host capping the path list cannot enable it.
	UnmergedCount int `json:"unmergedCount"`
	// CanSkip: true for cherryPick, revert and rebase; the hint names `git rebase --skip`, wanted when a stacked commit was already applied
	// (the automatic same-patch drop covers only the identical patch).
	CanSkip bool `json:"canSkip"`
}

// InProgressStateFiles is what gitops.ReadInProgressStateFiles reads off the per-worktree gitDir: plain data so ClassifyInProgress
// tests without a filesystem. A missing file is the zero value, never an error.
type InProgressStateFiles struct {
	MergeHead      *string
	CherryPickHead *string
	RevertHead     *string
	BisectLog      bool
	RebaseMergeDir bool
	RebaseApplyDir bool
	// RebaseApplyApplying is rebase-apply/applying's presence (git's marker, from wt-status.c): present for a plain `git am`, absent for
	// an apply-backend `git rebase`; both use the same rebase-apply/ directory.
	RebaseApplyApplying bool
	RebaseHeadName      *string
	RebaseOnto          *string
	SequencerDir        bool
	// SequencerTodoKind is the re-derived kind: with SequencerDir set but every *_HEAD file gone (a paused multi-commit revert or cherry-pick
	// finished with a plain `git commit`) the sequencer is mid-run. It reads sequencer/todo's first pending command, as wt-status.c does.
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
		// G26 rebase joins cherryPick/revert in offering Skip.
		CanSkip: kind == InProgressCherryPick || kind == InProgressRevert || kind == InProgressRebase,
	}
}

// ClassifyInProgress follows model/operation.ts precedence: rebase shadows everything (a conflicted rebase also leaves sequencer files), then merge,
// cherry-pick, revert, bisect, then a bare unmerged-paths fallback (resolved-then-reset, `git checkout -m`). AUTO_MERGE is no input: it lingers after an aborted cherry-pick.
func ClassifyInProgress(files InProgressStateFiles, unmergedPaths []string) *InProgressOperation {
	if files.RebaseMergeDir || files.RebaseApplyDir {
		if files.RebaseApplyDir && files.RebaseApplyApplying {
			// rebase-apply/ with an "applying" marker is a plain `git am`: `rebase --continue/--abort/--skip` all refuse. Report-only, every Can* flag false;
			// a dedicated `am` kind would change the git-ipc wire contract, so this reuses InProgressRebase with every action off.
			op := operationOf(InProgressRebase, inProgressInput{
				otherSha: files.RebaseOnto, headName: files.RebaseHeadName,
				canContinue: false, canAbort: false, isSequence: files.SequencerDir, unmergedPaths: unmergedPaths,
			})
			op.CanSkip = false // operationOf defaults CanSkip true for rebase; not here.
			return op
		}
		return operationOf(InProgressRebase, inProgressInput{
			otherSha: files.RebaseOnto, headName: files.RebaseHeadName,
			// G26: canContinue is true (see CanContinue).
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
		// No *_HEAD file is left (the paused commit was finished with a plain `git commit`), but the sequencer is mid-run and
		// `git status`/`--continue` still see it. SequencerTodoKind names which.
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

// kindLabel is the one sentence naming an in-progress operation, shared by the banner and every gated control's disabled tooltip.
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
