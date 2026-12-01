package gitpreflight

import "github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"

// HeadState mirrors gitclient.HeadState field for field and tag for tag (never imported directly
// — this package imports gitclient/porcelain and stdlib only, D3) so it stays convertible with a
// plain Go type conversion at gitsession's own boundary.
type HeadState struct {
	Kind string `json:"kind"`
	Name string `json:"name,omitempty"`
	SHA  string `json:"sha,omitempty"`
}

// DirtyPathsDisplayCap is StatusSummary.dirtyPaths' own display cap — applied by gitsession's
// handler, never here: the checkout/revert classifiers below must see the FULL, uncapped set (a
// wrong verdict is worse than a long dialog), so capping belongs at the one layer that knows what
// "too many to show" means.
const DirtyPathsDisplayCap = 200

// StatusCounts mirrors @kira/git-ipc's own StatusSummary.counts.
type StatusCounts struct {
	Staged    int `json:"staged"`
	Unstaged  int `json:"unstaged"`
	Untracked int `json:"untracked"`
	Unmerged  int `json:"unmerged"`
}

// StatusUpstream mirrors @kira/git-ipc's own StatusSummary.upstream.
type StatusUpstream struct {
	Name   string `json:"name"`
	Ahead  int    `json:"ahead"`
	Behind int    `json:"behind"`
}

// AutoFetchStatus mirrors @kira/git-ipc's own AutoFetchStatus: set only while auto-fetch is stopped
// by a permanent failure.
type AutoFetchStatus struct {
	State   string `json:"state"`
	Kind    string `json:"kind"`
	Message string `json:"message"`
	At      string `json:"at"`
}

// StatusSummary mirrors @kira/git-ipc's own StatusSummary field for field (D5's encoding rule).
type StatusSummary struct {
	Head           HeadState            `json:"head"`
	Upstream       *StatusUpstream      `json:"upstream,omitempty"`
	Counts         StatusCounts         `json:"counts"`
	IsClean        bool                 `json:"isClean"`
	DirtyPaths     []string             `json:"dirtyPaths"`
	DirtyTruncated bool                 `json:"dirtyTruncated"`
	InProgress     *InProgressOperation `json:"inProgress"`
	AutoFetch      *AutoFetchStatus     `json:"autoFetch"`
}

// HeadStateFromBranch derives HeadState from status --branch's own header — free, since
// statusAndInProgress already has this on hand, versus a third rev-parse/symbolic-ref spawn
// (gitclient.ResolveHead's own route). Unborn is exactly the rule: a named branch with no
// commit behind it yet ("(initial)"). Exported so gitsession's own headStateFromStatusBranch can
// call this instead of duplicating it, converting the result at its own boundary
// (this type's own doc comment).
func HeadStateFromBranch(b porcelain.StatusBranchInfo) HeadState {
	if b.Detached {
		return HeadState{Kind: "detached", SHA: b.OID}
	}
	if b.Unborn {
		return HeadState{Kind: "unborn", Name: b.HeadName}
	}
	return HeadState{Kind: "branch", Name: b.HeadName}
}

// SummarizeStatus is the wire-shaped fold from one porcelain.StatusResult (plus the in-progress
// classification, joined by the caller — gitsession's statusAndInProgress, never here) into
// StatusSummary — a direct port of model/status.ts's own summarizeStatus. dirtyPaths is always the
// FULL, uncapped list; DirtyTruncated is always false here (the cap is gitsession's own concern).
func SummarizeStatus(result porcelain.StatusResult, inProgress *InProgressOperation) StatusSummary {
	var staged, unstaged, untracked, unmerged int
	dirtyPaths := []string{}

	for _, e := range result.Entries {
		switch e.Kind {
		case "ordinary", "renamed":
			if e.Staged != '.' {
				staged++
			}
			if e.Unstaged != '.' {
				unstaged++
			}
			dirtyPaths = append(dirtyPaths, e.Path)
		case "unmerged":
			unmerged++
			dirtyPaths = append(dirtyPaths, e.Path)
		case "untracked":
			untracked++
			dirtyPaths = append(dirtyPaths, e.Path)
		case "ignored":
			// Never dirty — status only reports these at all when --ignored was passed, and this
			// chapter's classification has no use for a path git will never touch on checkout.
		}
	}

	var upstream *StatusUpstream
	if result.Branch.HasUpstream {
		upstream = &StatusUpstream{Name: result.Branch.Upstream, Ahead: result.Branch.Ahead, Behind: result.Branch.Behind}
	}

	return StatusSummary{
		Head:           HeadStateFromBranch(result.Branch),
		Upstream:       upstream,
		Counts:         StatusCounts{Staged: staged, Unstaged: unstaged, Untracked: untracked, Unmerged: unmerged},
		IsClean:        staged == 0 && unstaged == 0 && untracked == 0 && unmerged == 0,
		DirtyPaths:     dirtyPaths,
		DirtyTruncated: false,
		InProgress:     inProgress,
	}
}

// DirtyPath is the sibling fold ClassifyCheckout's own `dirty` input needs: every path git
// considers not-clean, discriminated tracked/untracked — the split §7.5's two blocker kinds
// (blockedByTracked/blockedByUntracked) are built from. An unmerged path counts as tracked: it has
// index stages, and blockedByTracked's remedy (discard) is the one that actually applies to it.
type DirtyPath struct {
	Path    string
	Tracked bool
}

// DirtyPaths ports model/status.ts's own dirtyPathsFrom.
func DirtyPaths(result porcelain.StatusResult) []DirtyPath {
	out := make([]DirtyPath, 0, len(result.Entries))
	for _, e := range result.Entries {
		switch e.Kind {
		case "ordinary", "renamed", "unmerged":
			out = append(out, DirtyPath{Path: e.Path, Tracked: true})
			// A rename's source is dirty too: git refuses a checkout that rewrites it.
			if e.Kind == "renamed" && e.OriginalPath != "" {
				out = append(out, DirtyPath{Path: e.OriginalPath, Tracked: true})
			}
		case "untracked":
			out = append(out, DirtyPath{Path: e.Path, Tracked: false})
		case "ignored":
		}
	}
	return out
}

// UnmergedPaths is ClassifyInProgress's own unmergedPaths input, shared by SummarizeStatus, both
// pre-flights and the executor's post-op read-back, so all four never drift on what "unmerged"
// means (repoService.ts's own unmergedPathsFrom).
func UnmergedPaths(result porcelain.StatusResult) []string {
	out := []string{}
	for _, e := range result.Entries {
		if e.Kind == "unmerged" {
			out = append(out, e.Path)
		}
	}
	return out
}
