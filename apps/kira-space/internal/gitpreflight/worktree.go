// The two worktree classifiers: pure functions over facts gitsession/worktree.go gathers, like
// ClassifyCheckout.
package gitpreflight

type WorktreeAddBlocker struct {
	Kind         string `json:"kind"` // "invalidPath"|"pathExists"|"branchCheckedOutElsewhere"|"branchExists"|"unknownStartPoint"
	Path         string `json:"path,omitempty"`
	Branch       string `json:"branch,omitempty"`
	WorktreePath string `json:"worktreePath,omitempty"` // branchCheckedOutElsewhere
	StartPoint   string `json:"startPoint,omitempty"`
}

// WorktreeAddNote mirrors the wire's notes: informational, never gates Verdict.
type WorktreeAddNote struct {
	Kind string `json:"kind"` // "pathInsideRepo"|"parentDirectoryMissing"|"detachedHead"
	Path string `json:"path,omitempty"`
}

type WorktreeAddPreflight struct {
	Path     string               `json:"path"`
	Mode     string               `json:"mode"` // "existingBranch"|"newBranch"|"detach"
	Branch   string               `json:"branch,omitempty"`
	Blockers []WorktreeAddBlocker `json:"blockers"`
	Notes    []WorktreeAddNote    `json:"notes"`
	Verdict  string               `json:"verdict"` // "clean" | "blocked"
	// "detachHere" is offered only when branchCheckedOutElsewhere is the sole blocker; never nil.
	Routes []string `json:"routes"`
}

type ClassifyWorktreeAddInput struct {
	Path       string
	Mode       string // "existingBranch" | "newBranch" | "detach"
	Branch     string // required for existingBranch/newBranch, "" for detach
	StartPoint string // required for newBranch/detach, "" for existingBranch (the branch name IS the commit-ish there)

	// PathExists: os.Stat on Path succeeded; git refuses an existing path, so this always blocks.
	PathExists     bool
	PathInsideRepo bool
	// PathInsideGitDir: Path is inside the git directory; blocks as invalidPath.
	PathInsideGitDir bool
	// ParentDirMissing: git creates the parent, so this is a note, not a blocker.
	ParentDirMissing bool

	// BranchCheckedOutElsewhere: the other worktree's path, from the refsSnapshot checkout
	// preflight already uses.
	BranchCheckedOutElsewhere *string
	// BranchExists: Mode is newBranch and Branch names an existing ref.
	BranchExists bool

	// StartPointResolves: the commit-ish passed to `worktree add` resolves; false only for garbage
	// input.
	StartPointResolves bool
}

// ClassifyWorktreeAdd reports all applicable blockers in order, plus three notes.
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

	// Offered only when branchCheckedOutElsewhere is the sole blocker; detaching fixes no other.
	routes := []string{}
	if len(blockers) == 1 && blockers[0].Kind == "branchCheckedOutElsewhere" {
		routes = append(routes, "detachHere")
	}

	return WorktreeAddPreflight{
		Path: in.Path, Mode: in.Mode, Branch: in.Branch,
		Blockers: blockers, Notes: notes, Verdict: verdict, Routes: routes,
	}
}

type WorktreeRemoveBlocker struct {
	Kind   string `json:"kind"` // "notAWorktree"|"mainWorktree"|"currentWorktree"|"openInAnotherWindow"|"locked"
	Path   string `json:"path,omitempty"`
	Reason string `json:"reason,omitempty"` // locked
}

type WorktreeRemovePreflight struct {
	Path                      string                  `json:"path"`
	Blockers                  []WorktreeRemoveBlocker `json:"blockers"`
	RequiresTypedConfirmation bool                    `json:"requiresTypedConfirmation"`
	// ConfirmToken fingerprints the uncommitted set; the server re-derives it and refuses a
	// mismatch, so discard deletes only what the user saw.
	ConfirmToken string   `json:"confirmToken,omitempty"`
	Routes       []string `json:"routes"`  // "force" — offered iff dirty and otherwise unblocked.
	Verdict      string   `json:"verdict"` // "clean" | "dirty" | "blocked"
}

type ClassifyWorktreeRemoveInput struct {
	Path string
	// IsWorktree: Path matched a `worktree list` entry exactly; false is the security check,
	// refusing destructive commands on arbitrary paths.
	IsWorktree          bool
	IsMainWorktree      bool
	IsCurrentWorktree   bool // this session's repo root; one half of the cross-window hazard.
	OpenInAnotherWindow bool // Registry.IsOpen(repoID); the other half of the hazard.
	LockedReason        *string
	DirtyToken          string
}

// ClassifyWorktreeRemove checks notAWorktree, mainWorktree, currentWorktree, openInAnotherWindow
// and locked unconditionally; only then does Dirty yield "dirty".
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
