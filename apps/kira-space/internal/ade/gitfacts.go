package ade

import (
	"context"
	"errors"
	"slices"
	"strings"
	"sync"
	"time"

	"github.com/jellydator/ttlcache/v3"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// adeRepoChangedDebounce coalesces a held repo's repo.changed per repo: a fetch touches several
// refs in a burst.
const adeRepoChangedDebounce = 250 * time.Millisecond

// branchFactsCacheCap and mergeTreeCacheCap bound two per-repo LRUs at 512 entries; tips are
// immutable, so only eviction invalidates.
const (
	branchFactsCacheCap = 512
	mergeTreeCacheCap   = 512
	patchIDCacheCap     = 32
	workingHashCap      = 8192
)

type DirtyEntry struct{ Code, Path string }

type PairFact struct {
	A, B      string
	Shared    []string
	Conflicts []string
	Checking  bool
	Failed    bool
}

type branchFactsKey struct{ TipParent, TipBranch string }

type branchFactsValue struct {
	Ahead, Behind int
	Files         []porcelain.NumstatEntry
}

type repoCaches struct {
	branch   *ttlcache.Cache[branchFactsKey, branchFactsValue]
	pairs    *rebaseCache // (tipA, tipB) -> conflicted paths of the pair's merge-tree
	contain  *ttlcache.Cache[containKey, containment]
	patchIDs *ttlcache.Cache[string, map[string]struct{}] // target tip -> patch ids of its recent commits
	commits  *ttlcache.Cache[string, string]              // printed sha -> full commit id (found shas only)
	ancestor *ttlcache.Cache[tipPair, bool]               // (older, newer) -> older is an ancestor of newer
	since    *ttlcache.Cache[tipPair, int]                // (older, newer) -> commits in older..newer
	counts   *ttlcache.Cache[tipPair, [2]int]             // (left, right) -> ahead, behind of left...right
	hashes   *ttlcache.Cache[workingStatKey, string]      // worktree file stat -> its review content hash

	ancestryMu  sync.Mutex
	ancestrySig string
	ancestry    map[string][]string
}

type tipPair struct{ from, to string }

func newRepoCaches() *repoCaches {
	b := ttlcache.New[branchFactsKey, branchFactsValue](ttlcache.WithCapacity[branchFactsKey, branchFactsValue](branchFactsCacheCap))
	m := ttlcache.New[rebaseKey, []string](ttlcache.WithCapacity[rebaseKey, []string](mergeTreeCacheCap))
	c := ttlcache.New[containKey, containment](ttlcache.WithCapacity[containKey, containment](branchFactsCacheCap))
	p := ttlcache.New[string, map[string]struct{}](ttlcache.WithCapacity[string, map[string]struct{}](patchIDCacheCap))
	r := ttlcache.New[string, string](ttlcache.WithCapacity[string, string](patchIDCacheCap))
	a := ttlcache.New[tipPair, bool](ttlcache.WithCapacity[tipPair, bool](branchFactsCacheCap))
	n := ttlcache.New[tipPair, int](ttlcache.WithCapacity[tipPair, int](branchFactsCacheCap))
	k := ttlcache.New[tipPair, [2]int](ttlcache.WithCapacity[tipPair, [2]int](branchFactsCacheCap))
	h := ttlcache.New[workingStatKey, string](ttlcache.WithCapacity[workingStatKey, string](workingHashCap))
	return &repoCaches{branch: b, pairs: m, contain: c, patchIDs: p, commits: r, ancestor: a, since: n, counts: k, hashes: h}
}

// resolveQueuedRef resolves a queued branch name: refs/heads/<b>, else the default remote's (review
// branches are often remote-only).
func resolveQueuedRef(inventory []porcelain.InventoryRef, short, defaultRemote string) (porcelain.InventoryRef, bool) {
	for _, r := range inventory {
		if r.Remote == "" && r.Short == short {
			return r, true
		}
	}
	if defaultRemote != "" {
		for _, r := range inventory {
			if r.Remote == defaultRemote && r.Short == short {
				return r, true
			}
		}
	}
	return porcelain.InventoryRef{}, false
}

// remoteRefOf is the remote ref a local branch tracks: its upstream when set, else the default
// remote's branch of the same name. Facts and push recording share it.
func remoteRefOf(inv []porcelain.InventoryRef, row porcelain.InventoryRef, defaultRemote string) (porcelain.InventoryRef, bool) {
	if row.Upstream != "" {
		for _, r := range inv {
			if r.Ref == row.Upstream {
				return r, true
			}
		}
		return porcelain.InventoryRef{}, false
	}
	if defaultRemote == "" {
		return porcelain.InventoryRef{}, false
	}
	return findRemoteRow(inv, defaultRemote, row.Short)
}

func dirtyCode(e porcelain.StatusEntry) (string, bool) {
	if e.Kind == "ignored" {
		return "", false
	}
	if e.Kind == "untracked" {
		return "??", true
	}
	if e.Staged == 'D' || e.Unstaged == 'D' {
		return "D", true
	}
	return "M", true
}

func toDirtyEntries(entries []porcelain.StatusEntry) []DirtyEntry {
	out := make([]DirtyEntry, 0, len(entries))
	for _, e := range entries {
		if code, ok := dirtyCode(e); ok {
			out = append(out, DirtyEntry{Code: code, Path: e.Path})
		}
	}
	return out
}

func resolveKind(row porcelain.InventoryRef, userEmail, override string) string {
	if override != "" {
		return override
	}
	if isMine(row.AuthorEmail, userEmail) {
		return model.AdeBranchKindMine
	}
	return model.AdeBranchKindReview
}

// isMine is the author-is-the-user rule: `git config user.email` matches the tip's author email.
func isMine(authorEmail, userEmail string) bool {
	return userEmail != "" && strings.EqualFold(authorEmail, userEmail)
}

type resolvedRef struct {
	row   porcelain.InventoryRef
	found bool
}

// resolveBaseRow: a short-ref base is the default remote's branch if it exists, else the local one.
func resolveBaseRow(inventory []porcelain.InventoryRef, short, defaultRemote string) (porcelain.InventoryRef, bool) {
	if defaultRemote != "" {
		if row, ok := findRemoteRow(inventory, defaultRemote, short); ok {
			return row, true
		}
	}
	for _, r := range inventory {
		if r.Remote == "" && r.Short == short {
			return r, true
		}
	}
	return porcelain.InventoryRef{}, false
}

// mainDisplay shortens MainRef's refname: `refs/heads/X` is name X, ref X; `refs/remotes/<r>/X` is
// name X, ref `<r>/X`.
func mainDisplay(full string) (name, ref string) {
	if rest, ok := strings.CutPrefix(full, "refs/heads/"); ok {
		return rest, rest
	}
	if rest, ok := strings.CutPrefix(full, "refs/remotes/"); ok {
		if i := strings.IndexByte(rest, '/'); i > 0 {
			return rest[i+1:], rest
		}
	}
	return full, full
}

// aheadBehind is entry.AheadBehind through the per-repo cache; ids are immutable, so entries never
// go stale. caches may be nil.
func aheadBehind(ctx context.Context, entry *gitsession.RepoEntry, caches *repoCaches, left, right string) (int, int, error) {
	key := tipPair{from: left, to: right}
	if caches != nil {
		if it := caches.counts.Get(key); it != nil {
			v := it.Value()
			return v[0], v[1], nil
		}
	}
	ahead, behind, err := entry.AheadBehind(ctx, left, right)
	if err != nil {
		return 0, 0, err
	}
	if caches != nil {
		caches.counts.Set(key, [2]int{ahead, behind}, ttlcache.DefaultTTL)
	}
	return ahead, behind, nil
}

func ancestrySignature(existing []string, tips, refs map[string]string) string {
	items := slices.Clone(existing)
	slices.Sort(items)
	var sb strings.Builder
	for _, it := range items {
		sb.WriteString(it + "\x00" + refs[it] + "\x00" + tips[it] + "\x01")
	}
	return sb.String()
}

func cloneAncestry(m map[string][]string) map[string][]string {
	out := make(map[string][]string, len(m))
	for k, v := range m {
		out[k] = slices.Clone(v)
	}
	return out
}

// computeAncestry is Ancestors input: which existing items are strict ancestors of each; also
// pairFacts' isAncestor data.
func computeAncestry(ctx context.Context, entry *gitsession.RepoEntry, caches *repoCaches, existing []string, tips, refs map[string]string) (map[string][]string, error) {
	sig := ancestrySignature(existing, tips, refs)
	caches.ancestryMu.Lock()
	if caches.ancestry != nil && caches.ancestrySig == sig {
		out := cloneAncestry(caches.ancestry)
		caches.ancestryMu.Unlock()
		return out, nil
	}
	caches.ancestryMu.Unlock()
	ancestryOf, err := queryAncestry(ctx, entry, existing, tips, refs)
	if err != nil {
		return nil, err
	}
	caches.ancestryMu.Lock()
	caches.ancestrySig, caches.ancestry = sig, cloneAncestry(ancestryOf)
	caches.ancestryMu.Unlock()
	return ancestryOf, nil
}

func queryAncestry(ctx context.Context, entry *gitsession.RepoEntry, existing []string, tips, refs map[string]string) (map[string][]string, error) {
	ancestryOf := make(map[string][]string, len(existing))
	refToItem := make(map[string]string, len(existing))
	for _, item := range existing {
		refToItem[refs[item]] = item
	}
	for _, item := range existing {
		var among []string
		for _, other := range existing {
			if other != item {
				among = append(among, refs[other])
			}
		}
		if len(among) == 0 {
			continue
		}
		merged, err := entry.Ancestors(ctx, tips[item], among)
		if err != nil {
			return nil, err
		}
		for _, refname := range merged {
			other := refToItem[refname]
			if tips[other] == tips[item] {
				continue // equal tip: never a strict ancestor
			}
			ancestryOf[item] = append(ancestryOf[item], other)
		}
	}
	return ancestryOf, nil
}

func findRemoteRow(inventory []porcelain.InventoryRef, remote, short string) (porcelain.InventoryRef, bool) {
	for _, rr := range inventory {
		if rr.Remote == remote && rr.Short == short {
			return rr, true
		}
	}
	return porcelain.InventoryRef{}, false
}

// remoteTwin is a local row's remote counterpart with commit counts: the upstream row, else the
// default remote's same-named branch.
func remoteTwin(ctx context.Context, entry *gitsession.RepoEntry, caches *repoCaches, inv []porcelain.InventoryRef, row porcelain.InventoryRef, defaultRemote string) (twin porcelain.InventoryRef, ahead, behind int, ok bool, err error) {
	if row.Upstream != "" {
		if row.UpstreamGone {
			return porcelain.InventoryRef{}, 0, 0, false, nil
		}
		for _, r := range inv {
			if r.Ref == row.Upstream {
				return r, row.UpstreamAhead, row.UpstreamBehind, true, nil
			}
		}
		return porcelain.InventoryRef{}, 0, 0, false, nil
	}
	if defaultRemote == "" {
		return porcelain.InventoryRef{}, 0, 0, false, nil
	}
	twin, found := findRemoteRow(inv, defaultRemote, row.Short)
	if !found {
		return porcelain.InventoryRef{}, 0, 0, false, nil
	}
	ahead, behind, err = aheadBehind(ctx, entry, caches, row.Tip, twin.Tip)
	if err != nil {
		return porcelain.InventoryRef{}, 0, 0, false, err
	}
	return twin, ahead, behind, true, nil
}

// rangeFacts caches ahead/behind/files by (parentTip, tip) in a 512-entry LRU: a git-cost step
// repeated per board build; ids are immutable.
func rangeFacts(ctx context.Context, entry *gitsession.RepoEntry, caches *repoCaches, parentTip, tip string) (branchFactsValue, error) {
	key := branchFactsKey{TipParent: parentTip, TipBranch: tip}
	if it := caches.branch.Get(key); it != nil {
		v := it.Value()
		return v, nil
	}
	ahead, behind, err := entry.AheadBehind(ctx, tip, parentTip)
	if err != nil {
		return branchFactsValue{}, err
	}
	files, err := entry.RangeChanges(ctx, parentTip, tip)
	if err != nil {
		return branchFactsValue{}, err
	}
	v := branchFactsValue{Ahead: ahead, Behind: behind, Files: files}
	caches.branch.Set(key, v, ttlcache.DefaultTTL)
	return v, nil
}

// computePairFacts wraps pairFacts with isAncestor/mergeTree callbacks; pair jobs key under their
// own repo id so they never join a branch check.
func computePairFacts(entry *gitsession.RepoEntry, caches *repoCaches, checker *rebaseChecker, repoID string, ancestryOf map[string][]string, pairItems []pairItem) []PairFact {
	isAncestorFn := func(x, y string) bool {
		for _, a := range ancestryOf[y] {
			if a == x {
				return true
			}
		}
		for _, a := range ancestryOf[x] {
			if a == y {
				return true
			}
		}
		return false
	}
	run := mergeTreeRun(entry)
	mergeTreeFn := func(tipA, tipB string) ([]string, bool, error) {
		key := rebaseKey{BaseTip: tipA, Tip: tipB}
		st, known := checker.peek(pairRepoID(repoID), caches.pairs, key)
		if !known {
			checker.request(rebaseJob{repoID: pairRepoID(repoID), key: key, cache: caches.pairs, run: run, branch: "pair", retries: pairCheckRetries})
			return nil, true, nil
		}
		switch st.Check {
		case conflictChecking:
			return nil, true, nil
		case conflictFailed:
			return nil, false, errors.New(st.Reason)
		}
		return st.Paths, false, nil
	}
	pairs := pairFacts(pairItems, isAncestorFn, mergeTreeFn)
	out := make([]PairFact, len(pairs))
	for i, p := range pairs {
		out[i] = PairFact{A: p.A, B: p.B, Shared: p.Shared, Conflicts: p.Conflicts, Checking: p.Checking, Failed: p.Failed}
	}
	return out
}

func pairRepoID(repoID string) string { return "pair:" + repoID }

func filesSet(changes []porcelain.NumstatEntry) map[string]bool {
	out := make(map[string]bool, len(changes))
	for _, c := range changes {
		out[c.Path] = true
	}
	return out
}

func forcePushRemote(ctx context.Context, entry *gitsession.RepoEntry, branch string) string {
	if inv, err := entry.BranchInventory(ctx); err == nil {
		for _, r := range inv {
			if r.Remote == "" && r.Short == branch && r.Upstream != "" {
				rest := strings.TrimPrefix(r.Upstream, "refs/remotes/")
				if i := strings.IndexByte(rest, '/'); i > 0 {
					return rest[:i]
				}
			}
		}
	}
	remote, _ := entry.DefaultRemote(ctx)
	return remote
}

// changeSize totals a range's files and lines; a binary row counts as a file with no lines.
func changeSize(files []porcelain.NumstatEntry) adewire.BranchChanges {
	c := adewire.BranchChanges{Files: len(files)}
	for _, f := range files {
		c.Added += f.Added
		c.Deleted += f.Deleted
	}
	return c
}
