package gitpreflight

import "github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"

// HeadState mirrors gitclient.HeadState field for field, tag for tag (no import), so gitsession
// converts directly.
type HeadState struct {
	Kind string `json:"kind"`
	Name string `json:"name,omitempty"`
	SHA  string `json:"sha,omitempty"`
}

// DirtyPathsDisplayCap is dirtyPaths' display cap, applied by gitsession's handler; classifiers
// need the full set.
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

// AutoFetchStatus mirrors @kira/git-ipc's, set only while auto-fetch is stopped by a permanent
// failure.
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

// HeadStateFromBranch derives HeadState from the status --branch header, saving a third spawn.
func HeadStateFromBranch(b porcelain.StatusBranchInfo) HeadState {
	if b.Detached {
		return HeadState{Kind: "detached", SHA: b.OID}
	}
	if b.Unborn {
		return HeadState{Kind: "unborn", Name: b.HeadName}
	}
	return HeadState{Kind: "branch", Name: b.HeadName}
}

// SummarizeStatus folds a StatusResult and in-progress classification into StatusSummary;
// dirtyPaths is uncapped, DirtyTruncated false.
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

// DirtyPath is ClassifyCheckout's `dirty` input: every not-clean path, split tracked/untracked into
// the two blocker kinds.
type DirtyPath struct {
	Path    string
	Tracked bool
}

// DirtyPaths lists every not-clean path.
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

// UnmergedPaths is ClassifyInProgress's unmergedPaths input, shared by every caller so none drift
// on "unmerged".
func UnmergedPaths(result porcelain.StatusResult) []string {
	out := []string{}
	for _, e := range result.Entries {
		if e.Kind == "unmerged" {
			out = append(out, e.Path)
		}
	}
	return out
}
