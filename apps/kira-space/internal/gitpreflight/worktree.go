// The two worktree classifiers: pure functions over facts gitsession/worktree.go gathers (a fresh `worktree list`, os.Stat,
// Registry.IsOpen), like ClassifyCheckout and ClassifyReset. No I/O.
package gitpreflight

// WorktreeAddBlocker mirrors the wire's blocker union, flattened with omitempty per kind-specific field.
type WorktreeAddBlocker struct {
	Kind         string `json:"kind"` // "invalidPath"|"pathExists"|"branchCheckedOutElsewhere"|"branchExists"|"unknownStartPoint"
	Path         string `json:"path,omitempty"`
	Branch       string `json:"branch,omitempty"`
	WorktreePath string `json:"worktreePath,omitempty"` // branchCheckedOutElsewhere
	StartPoint   string `json:"startPoint,omitempty"`
}

// WorktreeAddNote mirrors the wire's WorktreeAddPreflight notes: informational, never gates Verdict.
// pathInsideRepo is the example (git allows nesting a worktree inside its repository).
type WorktreeAddNote struct {
	Kind string `json:"kind"` // "pathInsideRepo"|"parentDirectoryMissing"|"detachedHead"
	Path string `json:"path,omitempty"`
}

// WorktreeAddPreflight mirrors the wire type field for field.
type WorktreeAddPreflight struct {
	Path     string               `json:"path"`
	Mode     string               `json:"mode"` // "existingBranch"|"newBranch"|"detach"
	Branch   string               `json:"branch,omitempty"`
	Blockers []WorktreeAddBlocker `json:"blockers"`
	Notes    []WorktreeAddNote    `json:"notes"`
	Verdict  string               `json:"verdict"` // "clean" | "blocked"
	// "detachHere" is offered iff branchCheckedOutElsewhere is the sole blocker, via a dialog button, never automatically. Never nil.
	Routes []string `json:"routes"`
}

// ClassifyWorktreeAddInput holds every fact gathered host-side; none is recomputed here.
type ClassifyWorktreeAddInput struct {
	Path       string
	Mode       string // "existingBranch" | "newBranch" | "detach"
	Branch     string // required for existingBranch/newBranch, "" for detach
	StartPoint string // required for newBranch/detach, "" for existingBranch (the branch name IS the commit-ish there)

	// PathExists: os.Stat on Path succeeded. Git refuses an existing non-empty path and, in most configurations, an empty directory, so this always blocks.
	PathExists bool
	// PathInsideRepo: Path is inside this repository's own working tree (named note).
	PathInsideRepo bool
	// PathInsideGitDir: Path is inside the git directory, where a checkout would corrupt metadata; blocks as invalidPath.
	PathInsideGitDir bool
	// ParentDirMissing: Path's parent does not exist; git creates it, so this is a note, not a blocker.
	ParentDirMissing bool

	// BranchCheckedOutElsewhere: the absolute worktree path when Mode is existingBranch and Branch is checked out in another worktree,
	// read from the refsSnapshot checkout pre-flight uses (no new spawn).
	BranchCheckedOutElsewhere *string
	// BranchExists: Mode is newBranch and Branch names an existing ref, from the same refs snapshot.
	BranchExists bool

	// StartPointResolves: the commit-ish passed to `worktree add` (StartPoint, or Branch for existingBranch) resolves to a commit.
	// False only for garbage input: the dialog's picker makes this a defensive re-check.
	StartPointResolves bool
}

// ClassifyWorktreeAdd reports all applicable blockers in order (invalidPath, pathExists, branchCheckedOutElsewhere, branchExists,
// unknownStartPoint) plus three notes. No field is nil.
func ClassifyWorktreeAdd(in ClassifyWorktreeAddInput) WorktreeAddPreflight {
	blockers := []WorktreeAddBlocker{}

	if in.Path == "" || in.PathInsideGitDir {
		blockers = append(blockers, WorktreeAddBlocker{Kind: "invalidPath", Path: in.Path})
	}
	if in.PathExists {
		blockers = append(blockers, WorktreeAddBlocker{Kind: "pathExists", Path: in.Path})
	}
	if in.Mode == "existingBranch" && in.BranchCheckedOutElsewhere != nil {
		blockers = append(blockers, WorktreeAddBlocker{
			Kind: "branchCheckedOutElsewhere", Branch: in.Branch, WorktreePath: *in.BranchCheckedOutElsewhere,
		})
	}
	if in.Mode == "newBranch" && in.BranchExists {
		blockers = append(blockers, WorktreeAddBlocker{Kind: "branchExists", Branch: in.Branch})
	}
	if !in.StartPointResolves {
		startPoint := in.StartPoint
		if in.Mode == "existingBranch" {
			startPoint = in.Branch
		}
		blockers = append(blockers, WorktreeAddBlocker{Kind: "unknownStartPoint", StartPoint: startPoint})
	}

	notes := []WorktreeAddNote{}
	if in.PathInsideRepo {
		notes = append(notes, WorktreeAddNote{Kind: "pathInsideRepo", Path: in.Path})
	}
	if in.ParentDirMissing {
		notes = append(notes, WorktreeAddNote{Kind: "parentDirectoryMissing", Path: in.Path})
	}
	if in.Mode == "detach" {
		notes = append(notes, WorktreeAddNote{Kind: "detachedHead", Path: in.Path})
	}

	verdict := "clean"
	if len(blockers) > 0 {
		verdict = "blocked"
	}

	// Offered iff branchCheckedOutElsewhere is the only blocker: the others (invalidPath, pathExists,
	// branchExists, unknownStartPoint) cannot be fixed by detaching.
	routes := []string{}
	if len(blockers) == 1 && blockers[0].Kind == "branchCheckedOutElsewhere" {
		routes = append(routes, "detachHere")
	}

	return WorktreeAddPreflight{
		Path: in.Path, Mode: in.Mode, Branch: in.Branch,
		Blockers: blockers, Notes: notes, Verdict: verdict, Routes: routes,
	}
}

// WorktreeRemoveBlocker mirrors the wire union, flattened.
type WorktreeRemoveBlocker struct {
	Kind   string `json:"kind"` // "notAWorktree"|"mainWorktree"|"currentWorktree"|"openInAnotherWindow"|"locked"
	Path   string `json:"path,omitempty"`
	Reason string `json:"reason,omitempty"` // locked
}

// WorktreeRemovePreflight mirrors the wire type field for field.
type WorktreeRemovePreflight struct {
	Path                      string                  `json:"path"`
	Blockers                  []WorktreeRemoveBlocker `json:"blockers"`
	RequiresTypedConfirmation bool                    `json:"requiresTypedConfirmation"`
	// ConfirmToken fingerprints the uncommitted set (kinds, statuses, paths), set only when RequiresTypedConfirmation is true.
	// The client echoes it; the server re-derives it and refuses a mismatch, so discard deletes only the set the user saw.
	ConfirmToken string   `json:"confirmToken,omitempty"`
	Routes       []string `json:"routes"`  // "force" — offered iff dirty and otherwise unblocked.
	Verdict      string   `json:"verdict"` // "clean" | "dirty" | "blocked"
}

// ClassifyWorktreeRemoveInput holds the facts gathered host-side.
type ClassifyWorktreeRemoveInput struct {
	Path string
	// IsWorktree: Path matched a `worktree list` entry exactly (absolute path). False is the security check: the app never runs a
	// destructive command on a caller-supplied arbitrary path, so it refuses before the other checks.
	IsWorktree          bool
	IsMainWorktree      bool
	IsCurrentWorktree   bool // this session's repo root; one half of the cross-window hazard.
	OpenInAnotherWindow bool // Registry.IsOpen(repoID); the other half of the hazard.
	LockedReason        *string
	// DirtyToken fingerprints the uncommitted set, computed host-side; "" means clean.
	DirtyToken string
}

// ClassifyWorktreeRemove checks notAWorktree (the security gate), mainWorktree, currentWorktree, openInAnotherWindow and locked, all
// unconditional (--force covers only dirty). Only when all are clear does Dirty yield the "dirty" verdict, a force route and a token.
func ClassifyWorktreeRemove(in ClassifyWorktreeRemoveInput) WorktreeRemovePreflight {
	blockers := []WorktreeRemoveBlocker{}
	if !in.IsWorktree {
		blockers = append(blockers, WorktreeRemoveBlocker{Kind: "notAWorktree", Path: in.Path})
	}
	if in.IsMainWorktree {
		blockers = append(blockers, WorktreeRemoveBlocker{Kind: "mainWorktree"})
	}
	if in.IsCurrentWorktree {
		blockers = append(blockers, WorktreeRemoveBlocker{Kind: "currentWorktree"})
	}
	if in.OpenInAnotherWindow {
		blockers = append(blockers, WorktreeRemoveBlocker{Kind: "openInAnotherWindow"})
	}
	if in.LockedReason != nil {
		blockers = append(blockers, WorktreeRemoveBlocker{Kind: "locked", Reason: *in.LockedReason})
	}

	if len(blockers) > 0 {
		return WorktreeRemovePreflight{Path: in.Path, Blockers: blockers, Routes: []string{}, Verdict: "blocked"}
	}

	if in.DirtyToken != "" {
		return WorktreeRemovePreflight{
			Path: in.Path, Blockers: blockers,
			RequiresTypedConfirmation: true, ConfirmToken: in.DirtyToken,
			Routes: []string{"force"}, Verdict: "dirty",
		}
	}

	return WorktreeRemovePreflight{Path: in.Path, Blockers: blockers, Routes: []string{}, Verdict: "clean"}
}
