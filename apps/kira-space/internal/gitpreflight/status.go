package gitpreflight

import "github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"

// HeadState mirrors gitclient.HeadState field for field and tag for tag (not imported: this package imports only gitclient/porcelain and stdlib), so a plain type conversion works at gitsession's boundary.
type HeadState struct {
	Kind string `json:"kind"`
	Name string `json:"name,omitempty"`
	SHA  string `json:"sha,omitempty"`
}

// DirtyPathsDisplayCap is StatusSummary.dirtyPaths' display cap, applied by gitsession's handler, never here: the checkout/revert classifiers must see the full
// uncapped set (a wrong verdict is worse than a long dialog).
const DirtyPathsDisplayCap = 200

// StatusCounts mirrors @kira/git-ipc's StatusSummary.counts.
type StatusCounts struct {
	Staged    int `json:"staged"`
	Unstaged  int `json:"unstaged"`
	Untracked int `json:"untracked"`
	Unmerged  int `json:"unmerged"`
}

// StatusUpstream mirrors @kira/git-ipc's StatusSummary.upstream.
type StatusUpstream struct {
	Name   string `json:"name"`
	Ahead  int    `json:"ahead"`
	Behind int    `json:"behind"`
}

// AutoFetchStatus mirrors @kira/git-ipc's AutoFetchStatus: set only while auto-fetch is stopped by a permanent failure.
type AutoFetchStatus struct {
	State   string `json:"state"`
	Kind    string `json:"kind"`
	Message string `json:"message"`
	At      string `json:"at"`
}

// StatusSummary mirrors @kira/git-ipc's StatusSummary field for field.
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

// HeadStateFromBranch derives HeadState from the status --branch header, free since statusAndInProgress has it, versus a third rev-parse/symbolic-ref spawn.
func HeadStateFromBranch(b porcelain.StatusBranchInfo) HeadState {
	if b.Detached {
		return HeadState{Kind: "detached", SHA: b.OID}
	}
	if b.Unborn {
		return HeadState{Kind: "unborn", Name: b.HeadName}
	}
	return HeadState{Kind: "branch", Name: b.HeadName}
}

// SummarizeStatus folds one porcelain.StatusResult plus the caller-joined in-progress classification into StatusSummary (port of model/status.ts summarizeStatus).
// dirtyPaths is always the full list; DirtyTruncated is always false here (the cap is gitsession's).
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

// DirtyPath is the sibling fold ClassifyCheckout's `dirty` input needs: every not-clean path, split tracked/untracked into the two blocker kinds.
type DirtyPath struct {
	Path    string
	Tracked bool
}

// DirtyPaths ports model/status.ts's dirtyPathsFrom.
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

// UnmergedPaths is ClassifyInProgress's unmergedPaths input, shared by SummarizeStatus, both pre-flights and the executor's post-op read-back so none drift on "unmerged" (repoService.ts unmergedPathsFrom).
func UnmergedPaths(result porcelain.StatusResult) []string {
	out := []string{}
	for _, e := range result.Entries {
		if e.Kind == "unmerged" {
			out = append(out, e.Path)
		}
	}
	return out
}
