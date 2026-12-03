package gitsession

import (
	"context"
	"strings"
	"sync"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitreview"
)

// reviewRangeCountSlot remembers one rev-list --count for a <base>..<branch> pair; ranged graph.*
// handlers peek, a miss falls back to logsession. One slot, not a map.
type reviewRangeCountSlot struct {
	mu           sync.Mutex
	base, branch string
	count        int
	valid        bool
}

func (s *reviewRangeCountSlot) remember(base, branch string, n int) {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.base, s.branch, s.count, s.valid = base, branch, n, true
}

// take peeks without consuming the slot.
func (s *reviewRangeCountSlot) take(base, branch string) *int {
	s.mu.Lock()
	defer s.mu.Unlock()
	if !s.valid || s.base != base || s.branch != branch {
		return nil
	}
	n := s.count
	return &n
}

func (s *reviewRangeCountSlot) drop() {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.valid = false
}

// RememberRangeCount records n for base..branch on a "ready" outcome.
func (e *RepoEntry) RememberRangeCount(base, branch string, n int) {
	e.rangeCount.remember(base, branch, n)
}

// TakeRangeCount peeks the slot without blocking: nil on a miss, so gitrpc falls back to
// logsession's count.
func (e *RepoEntry) TakeRangeCount(base, branch string) *int {
	return e.rangeCount.take(base, branch)
}

// originHead is `symbolic-ref --short refs/remotes/origin/HEAD`: exit 128 folds into ""; ctx.Err()
// is checked first so a cancelled read is not "no default branch".
func (e *RepoEntry) originHead(ctx context.Context) (string, error) {
	return metaGet(e.meta, "originHead", func() (string, error) { return e.readOriginHead(ctx) })
}

func (e *RepoEntry) readOriginHead(ctx context.Context) (string, error) {
	res, err := e.runAllowingExit(ctx, porcelain.OriginHeadArgs(), 0, 128)
	if err != nil {
		return "", err
	}
	if res.ExitCode != 0 {
		if err := ctx.Err(); err != nil {
			return "", err
		}
		return "", nil
	}
	return strings.TrimSpace(string(res.Stdout)), nil
}

// sharesHistory is `merge-base`: exit 0 shares history, exit 1 is "unrelated", anything else is a
// classified error.
func (e *RepoEntry) sharesHistory(ctx context.Context, base, branch string) (bool, error) {
	_, ok, err := e.mergeBase(ctx, base, branch)
	return ok, err
}

// countRange is `rev-list --count <base>..<branch>`; exit 128 classifies via runOne.
func (e *RepoEntry) countRange(ctx context.Context, base, branch string) (int, error) {
	out, err := e.runOne(ctx, porcelain.CountRangeArgs(base, branch))
	if err != nil {
		return 0, err
	}
	return porcelain.ParseCount(out)
}

// findBranchRef resolves a short name against cached branches, then remote branches.
func findBranchRef(snapshot RefsResult, shortName string) (porcelain.RefRow, bool) {
	for _, r := range snapshot.Branches {
		if r.ShortName == shortName {
			return r, true
		}
	}
	for _, r := range snapshot.RemoteBranches {
		if r.ShortName == shortName {
			return r, true
		}
	}
	return porcelain.RefRow{}, false
}

// naturalResolution is the git-free probe with OriginHead ""; only if it falls through (Reason !=
// "upstream") does the one spawn run.
func (e *RepoEntry) naturalResolution(ctx context.Context, branchRef porcelain.RefRow, snapshot RefsResult, candidates []string) (gitreview.Core, error) {
	probe := gitreview.ResolveBase(gitreview.Input{
		Branch: branchRef, Branches: snapshot.Branches, RemoteBranches: snapshot.RemoteBranches,
	})
	originHead := ""
	if probe.Reason != gitreview.ReasonUpstream {
		oh, err := e.originHead(ctx)
		if err != nil {
			return gitreview.Core{}, err
		}
		originHead = oh
	}
	return gitreview.ResolveBase(gitreview.Input{
		Branch: branchRef, Branches: snapshot.Branches, RemoteBranches: snapshot.RemoteBranches,
		OriginHead: originHead, Candidates: candidates,
	}), nil
}

// ResolveReviewBase is review.resolveBase, computed fresh on every call.
func (e *RepoEntry) ResolveReviewBase(ctx context.Context, branch string, base *string) (gitreview.BaseResolution, error) {
	candidates := e.RepoSettings().ReviewBaseCandidates
	if len(candidates) == 0 {
		candidates = gitreview.DefaultBaseCandidates
	}

	gen := e.cacheGeneration()
	snapshot, err := e.Refs(ctx)
	if err != nil {
		return gitreview.BaseResolution{}, err
	}

	branchRef, ok := findBranchRef(snapshot, branch)
	if !ok {
		return gitreview.BaseResolution{
			Branch: branch, Base: nil, Reason: gitreview.ReasonNone,
			Range: gitreview.RangeState{Kind: "ask"}, Candidates: []gitreview.Candidate{},
		}, nil
	}

	natural, err := e.naturalResolution(ctx, branchRef, snapshot, candidates)
	if err != nil {
		return gitreview.BaseResolution{}, err
	}

	// candidates always reflects the natural resolution, even on override, so the picker's
	// shortlist stays stable.
	resolvedBase, reason := natural.Base, natural.Reason
	if base != nil {
		b := *base
		resolvedBase, reason = &b, gitreview.ReasonOverride
	}

	if resolvedBase == nil {
		return gitreview.BaseResolution{
			Branch: branch, Base: nil, Reason: reason,
			Range: gitreview.RangeState{Kind: "ask"}, Candidates: natural.Candidates,
		}, nil
	}

	// merge-base runs before rev-list --count: an unrelated pair never counts.
	shares, err := e.sharesHistory(ctx, *resolvedBase, branch)
	if err != nil {
		return gitreview.BaseResolution{}, err
	}
	if !shares {
		return gitreview.BaseResolution{
			Branch: branch, Base: resolvedBase, Reason: reason,
			Range: gitreview.RangeState{Kind: "unrelated"}, Candidates: natural.Candidates,
		}, nil
	}

	count, err := e.countRange(ctx, *resolvedBase, branch)
	if err != nil {
		return gitreview.BaseResolution{}, err
	}
	if count == 0 {
		return gitreview.BaseResolution{
			Branch: branch, Base: resolvedBase, Reason: reason,
			Range: gitreview.RangeState{Kind: "empty"}, Candidates: natural.Candidates,
		}, nil
	}

	if e.cacheGeneration() == gen {
		e.RememberRangeCount(*resolvedBase, branch, count)
	}
	n := count
	return gitreview.BaseResolution{
		Branch: branch, Base: resolvedBase, Reason: reason,
		Range:      gitreview.RangeState{Kind: "ready", CommitCount: &n},
		Candidates: natural.Candidates,
	}, nil
}
