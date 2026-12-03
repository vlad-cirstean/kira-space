package ade

import "sort"

// Pure fact rules the v2 board shares: pairFacts, mergedRule and atRisk; git-backed assembly lives
// in gitfacts.go and board_facts.go.

type pairItem struct {
	Item, Tip string
	Kind      string // "mine" | "review" | "parked"
	Merged    bool
	Files     map[string]bool
}

type pair struct {
	A, B      string
	Shared    []string
	Conflicts []string
	// Checking is set while the pair's merge-tree check runs; Conflicts is empty until it lands.
	Checking bool
	// Failed is set when the pair's check failed for good: Conflicts is empty but unknown.
	Failed bool
}

// pairFacts computes the conflict table: per unordered pair sharing files, it calls mergeTree(tipA,
// tipB); pending shows Checking, an error Failed.
func pairFacts(items []pairItem, isAncestor func(x, y string) bool, mergeTree func(tipA, tipB string) (paths []string, pending bool, err error)) []pair {
	var pairs []pair
	for i := 0; i < len(items); i++ {
		for j := i + 1; j < len(items); j++ {
			a, b, ok := orderPair(items[i], items[j])
			if !ok {
				continue
			}
			if a.Merged || b.Merged || a.Kind == "parked" || b.Kind == "parked" {
				continue
			}
			if isAncestor(a.Item, b.Item) {
				continue
			}
			shared := sharedFiles(a.Files, b.Files)
			if len(shared) == 0 {
				continue
			}
			conflictedPaths, pending, err := mergeTree(a.Tip, b.Tip)
			if err != nil {
				conflictedPaths = nil
			}
			pairs = append(pairs, pair{A: a.Item, B: b.Item, Shared: shared, Conflicts: intersectSorted(conflictedPaths, shared), Checking: pending && err == nil, Failed: err != nil})
		}
	}
	sort.Slice(pairs, func(i, j int) bool {
		if pairs[i].A != pairs[j].A {
			return pairs[i].A < pairs[j].A
		}
		return pairs[i].B < pairs[j].B
	})
	return pairs
}

// orderPair applies kind filter and ordering: a mine×review pair orders `a` mine; a mine×mine pair
// orders by name.
func orderPair(x, y pairItem) (a, b pairItem, ok bool) {
	switch {
	case x.Kind == "mine" && y.Kind == "mine":
		if x.Item <= y.Item {
			return x, y, true
		}
		return y, x, true
	case x.Kind == "mine" && y.Kind == "review":
		return x, y, true
	case y.Kind == "mine" && x.Kind == "review":
		return y, x, true
	default:
		return pairItem{}, pairItem{}, false
	}
}

func sharedFiles(a, b map[string]bool) []string {
	var out []string
	for f := range a {
		if b[f] {
			out = append(out, f)
		}
	}
	sort.Strings(out)
	return out
}

func intersectSorted(paths, shared []string) []string {
	sharedSet := make(map[string]bool, len(shared))
	for _, s := range shared {
		sharedSet[s] = true
	}
	var out []string
	for _, p := range paths {
		if sharedSet[p] {
			out = append(out, p)
		}
	}
	sort.Strings(out)
	return out
}

// mergedRule: merged iff the tip is reachable from main and the branch has own commits, or a
// recorded merge holds at exactly the tip.
func mergedRule(tipInMain, ownCommits, recordedAtTip bool) bool {
	return (tipInMain && ownCommits) || recordedAtTip
}

type atRiskInput struct {
	IsNewWork         bool
	Kind              string // "mine" | "review" | "parked" — ignored when IsNewWork
	Merged            bool
	HasLinkedWorktree bool
	// DirtyCount is the linked (or main) worktree's dirty-path count; unread when HasLinkedWorktree
	// is false.
	DirtyCount int
	// UnmergedAheadOfMain is count(mainRef..tip); unread for review or a merged branch.
	UnmergedAheadOfMain int
}

type atRiskResult struct {
	Dirty    int
	Unmerged int
}

// atRisk: dirty paths count for any branch with a linked worktree, never new work; unmerged commits
// count only for mine or parked.
func atRisk(in atRiskInput) atRiskResult {
	if in.IsNewWork {
		return atRiskResult{}
	}
	var out atRiskResult
	if in.HasLinkedWorktree {
		out.Dirty = in.DirtyCount
	}
	if (in.Kind == "mine" || in.Kind == "parked") && !in.Merged {
		out.Unmerged = in.UnmergedAheadOfMain
	}
	return out
}
