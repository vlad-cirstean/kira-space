package gitpreflight

import "strings"

// CheckoutTarget mirrors @kira/git-ipc's own CheckoutPreflight.target.
type CheckoutTarget struct {
	Kind string `json:"kind"` // RefKind ("branch"|"remoteBranch"|"tag") | "sha"
	Name string `json:"name"`
}

// CreatesTracking mirrors @kira/git-ipc's own CheckoutPreflight.createsTracking.
type CreatesTracking struct {
	Branch   string `json:"branch"`
	Upstream string `json:"upstream"`
}

// CheckoutBlocker mirrors @kira/git-ipc's CheckoutBlocker union as one struct with a kind
// discriminant.
type CheckoutBlocker struct {
	Kind         string               `json:"kind"`
	Paths        []string             `json:"paths,omitempty"`
	Operation    *InProgressOperation `json:"operation,omitempty"`
	Branch       string               `json:"branch,omitempty"`
	WorktreePath string               `json:"worktreePath,omitempty"`
}

// CheckoutPreflight mirrors @kira/git-ipc's own CheckoutPreflight field for field.
type CheckoutPreflight struct {
	Target          CheckoutTarget    `json:"target"`
	Detaches        bool              `json:"detaches"`
	CreatesTracking *CreatesTracking  `json:"createsTracking,omitempty"`
	Carried         []string          `json:"carried"`
	Blockers        []CheckoutBlocker `json:"blockers"`
	Verdict         string            `json:"verdict"` // "clean" | "cleanCarry" | "blocked"
	// Routes: "discard" | "stashAndCarry" | "autoStash" | "detachHere". Verdict stays "blocked"
	// when a route exists, as git does; routing around it is client policy.
	Routes []string `json:"routes"`
}

// ClassifyCheckoutInput is ClassifyCheckout's parameter object.
type ClassifyCheckoutInput struct {
	Target CheckoutTarget
	// Mode is the request's explicit choice ("switch"|"detach"); "detach" makes a remote branch a
	// plain detached checkout, not derivable from Target.Kind.
	Mode  string
	Dirty []DirtyPath
	// Rewritten is T: paths the checkout would rewrite (`git diff --name-only -z HEAD <target>`).
	Rewritten []string
	// TargetTreePaths is reserved for a caller with a real target-tree path set; never read here.
	TargetTreePaths map[string]bool
	InProgress      *InProgressOperation
	// CheckedOutIn: absolute path of the other linked worktree that has the target ref checked out.
	CheckedOutIn *string
	// StashAvailable is false until preflightCheckout passes true, which enables "stashAndCarry".
	StashAvailable bool
}

// ClassifyCheckout is a set intersection, not a merge simulation: git refuses even an identical
// local edit.
func ClassifyCheckout(in ClassifyCheckoutInput) CheckoutPreflight {
	rewrittenSet := make(map[string]bool, len(in.Rewritten))
	for _, p := range in.Rewritten {
		rewrittenSet[p] = true
	}

	trackedBlocked := []string{}
	untrackedBlocked := []string{}
	carried := []string{}
	for _, d := range in.Dirty {
		if rewrittenSet[d.Path] {
			if d.Tracked {
				trackedBlocked = append(trackedBlocked, d.Path)
			} else {
				untrackedBlocked = append(untrackedBlocked, d.Path)
			}
			continue
		}
		carried = append(carried, d.Path)
	}

	blockers := []CheckoutBlocker{}
	if in.InProgress != nil {
		blockers = append(blockers, CheckoutBlocker{Kind: "inProgressOperation", Operation: in.InProgress})
	}
	if in.CheckedOutIn != nil {
		blockers = append(blockers, CheckoutBlocker{Kind: "worktreeConflict", Branch: in.Target.Name, WorktreePath: *in.CheckedOutIn})
	}
	if len(untrackedBlocked) > 0 {
		blockers = append(blockers, CheckoutBlocker{Kind: "blockedByUntracked", Paths: untrackedBlocked})
	}
	if len(trackedBlocked) > 0 {
		blockers = append(blockers, CheckoutBlocker{Kind: "blockedByTracked", Paths: trackedBlocked})
	}

	verdict := "clean"
	switch {
	case len(blockers) > 0:
		verdict = "blocked"
	case len(carried) > 0:
		verdict = "cleanCarry"
	}

	// Discard cannot clear an untracked block: when one is present no route helps.
	routes := []string{}
	if len(trackedBlocked) > 0 && len(untrackedBlocked) == 0 {
		routes = append(routes, "discard")
		if in.StashAvailable {
			routes = append(routes, "stashAndCarry")
		}
	}
	// autoStash is the only route clearing an untracked block too (`stash push -u`); withheld
	// mid-operation, since `stash push` mid-conflict fails with empty stderr.
	if in.StashAvailable && in.InProgress == nil && (len(trackedBlocked) > 0 || len(untrackedBlocked) > 0) {
		routes = append(routes, "autoStash")
	}
	// Offered for a worktree-conflict blocker on a branch target: `git switch --detach` succeeds
	// where a plain switch exits 128.
	if in.CheckedOutIn != nil && in.InProgress == nil && in.Mode == "switch" &&
		(in.Target.Kind == "branch" || in.Target.Kind == "remoteBranch") {
		routes = append(routes, "detachHere")
	}

	// A tag or raw sha always detaches; a branch target detaches only on explicit "detach" mode,
	// which skips creating a tracking branch.
	detaches := in.Mode == "detach" || in.Target.Kind == "tag" || in.Target.Kind == "sha"
	var creates *CreatesTracking
	if in.Mode == "switch" && in.Target.Kind == "remoteBranch" {
		creates = &CreatesTracking{Branch: stripRemotePrefix(in.Target.Name), Upstream: in.Target.Name}
	}

	return CheckoutPreflight{
		Target: in.Target, Detaches: detaches, CreatesTracking: creates,
		Carried: carried, Blockers: blockers, Verdict: verdict, Routes: routes,
	}
}

// stripRemotePrefix maps "origin/topic" to "topic"; a remote name with a slash defeats this
// heuristic.
func stripRemotePrefix(remoteBranchName string) string {
	if i := strings.IndexByte(remoteBranchName, '/'); i >= 0 {
		return remoteBranchName[i+1:]
	}
	return remoteBranchName
}
