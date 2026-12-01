package gitpreflight

import (
	"strings"
)

// StashBranchName is StashBranchPreflight.name's own shape.
type StashBranchName struct {
	Valid  bool    `json:"valid"`
	Error  *string `json:"error,omitempty"`
	Exists bool    `json:"exists"`
}

// StashBranchPreflight mirrors @kira/git-ipc's own StashBranchPreflight field for field — no
// `prediction` field at all (probe 11: `stash branch <name> <sha>` creates the branch at the
// stash's own base, so the apply half is clean by construction and gets no merge-tree prediction).
type StashBranchPreflight struct {
	Name     StashBranchName   `json:"name"`
	Checkout CheckoutPreflight `json:"checkout"`
	Verdict  string            `json:"verdict"` // "clean" | "invalidName" | "blocked"
}

// ClassifyStashBranchInput is ClassifyStashBranch's own input — a direct port of
// preflight/stashPop.ts's classifyStashBranch parameter object.
type ClassifyStashBranchInput struct {
	Name                string
	ExistingBranchNames map[string]bool
	Checkout            CheckoutPreflight
}

// validateRefName is preflight/tag.ts's own validateRefName, ported verbatim (three rules, no
// more) — the one small piece classifyStashBranch needs that no Go port existed for yet:
// TagCreatePreflight (tag.ts's other export) is never wire-carried, so it needed no Go copy of
// this specific function; StashBranchPreflight IS wire-carried, so it needs it.
func validateRefName(name string) (valid bool, errMsg string) {
	if name == "" {
		return false, "Name cannot be empty."
	}
	if strings.HasPrefix(name, "-") {
		return false, "Name cannot start with '-'."
	}
	if strings.Contains(name, "@{") {
		return false, "Name cannot contain '@{' (reserved by git's reflog shorthand)."
	}
	return true, ""
}

// ClassifyStashBranch is the stash-branch classifier — a direct Go port of
// preflight/stashPop.ts's classifyStashBranch: `stash branch <name> <sha>` creates the branch
// at the stash's own base then applies against that same base, so the apply half is clean by
// construction — what CAN fail is the branch-creation half, exactly like any other
// checkout, hence the composed CheckoutPreflight here rather than a bespoke blocker set.
func ClassifyStashBranch(in ClassifyStashBranchInput) StashBranchPreflight {
	valid, errMsg := validateRefName(in.Name)
	exists := in.ExistingBranchNames[in.Name]

	if !valid {
		var errPtr *string
		if errMsg != "" {
			errPtr = &errMsg
		}
		return StashBranchPreflight{
			Name:     StashBranchName{Valid: false, Error: errPtr, Exists: exists},
			Checkout: in.Checkout, Verdict: "invalidName",
		}
	}
	if exists {
		msg := "A branch with this name already exists."
		return StashBranchPreflight{
			Name:     StashBranchName{Valid: true, Error: &msg, Exists: true},
			Checkout: in.Checkout, Verdict: "invalidName",
		}
	}

	verdict := "clean"
	if len(in.Checkout.Blockers) > 0 {
		verdict = "blocked"
	}
	return StashBranchPreflight{
		Name:     StashBranchName{Valid: true, Error: nil, Exists: false},
		Checkout: in.Checkout, Verdict: verdict,
	}
}
