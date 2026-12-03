package gitpreflight

import (
	"strings"
)

// StashBranchName is StashBranchPreflight.name's shape.
type StashBranchName struct {
	Valid  bool    `json:"valid"`
	Error  *string `json:"error,omitempty"`
	Exists bool    `json:"exists"`
}

// StashBranchPreflight mirrors @kira/git-ipc's StashBranchPreflight field for field, with no `prediction`: `stash branch <name> <sha>` creates the branch at the stash's base (probe 11),
// so the apply half is clean by construction.
type StashBranchPreflight struct {
	Name     StashBranchName   `json:"name"`
	Checkout CheckoutPreflight `json:"checkout"`
	Verdict  string            `json:"verdict"` // "clean" | "invalidName" | "blocked"
}

// ClassifyStashBranchInput is ClassifyStashBranch's input, a direct port of preflight/stashPop.ts's classifyStashBranch parameter object.
type ClassifyStashBranchInput struct {
	Name                string
	ExistingBranchNames map[string]bool
	Checkout            CheckoutPreflight
}

// validateRefName is preflight/tag.ts's validateRefName ported verbatim (three rules). TagCreatePreflight is never wire-carried so needed no Go copy, but StashBranchPreflight is.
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

// ClassifyStashBranch: `stash branch <name> <sha>` creates the branch at the stash's base, so the apply
// half is clean by construction; only branch creation can fail, hence the composed CheckoutPreflight.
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
