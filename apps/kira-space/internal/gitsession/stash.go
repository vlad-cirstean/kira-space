package gitsession

import (
	"context"
	"errors"

	"golang.org/x/sync/errgroup"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
)

// ErrStashNotFound is stash.show/preflight.stashBranch's own answer for a sha
// that no longer names any entry in the stash list — a caller mistake (the webview only ever passes
// a sha it read out of a previous stash.list result) or a genuine race (the stack changed between
// list and this call). gitrpc maps this to E_BAD_REQUEST, same as every other "the caller's own
// data is now stale" case the neighbours already use (mapDetailError, detail.go).
var ErrStashNotFound = errors.New("gitsession: no stash entry matches this sha")

// distinctBaseShas collects every distinct StashEntry.BaseSha, preserving first-seen order — the
// small set StashBaseSubjectArgs' own batch spawn resolves in one call.
func distinctBaseShas(entries []porcelain.StashEntry) []string {
	seen := make(map[string]bool, len(entries))
	var out []string
	for _, e := range entries {
		if !seen[e.BaseSha] {
			seen[e.BaseSha] = true
			out = append(out, e.BaseSha)
		}
	}
	return out
}

// resolveBaseSubjects resolves every distinct StashEntry.BaseSha in provisional to its own commit
// subject (model/stash.ts's own doc comment — %gs cannot name a PARENT commit's subject), via one
// small batch spawn (StashBaseSubjectArgs) skipped entirely when provisional has no base shas.
func (e *RepoEntry) resolveBaseSubjects(ctx context.Context, provisional []porcelain.StashEntry) (map[string]string, error) {
	baseShas := distinctBaseShas(provisional)
	if len(baseShas) == 0 {
		return map[string]string{}, nil
	}
	subjRaw, err := e.runOne(ctx, porcelain.StashBaseSubjectArgs(baseShas))
	if err != nil {
		return nil, err
	}
	return porcelain.ParseStashBaseSubjects(subjRaw)
}

// StashList is stash.list's own query: one spawn (StashListArgs) plus
// resolveBaseSubjects. Deliberately uncached: every mutating stash op and every stash preflight
// re-reads this immediately before acting, as its own sha-verification race guard (the contract's
// own "the service verifies... immediately before writing" convention) — a stale cached value here
// would be actively wrong, not merely imprecise.
func (e *RepoEntry) StashList(ctx context.Context) ([]porcelain.StashEntry, error) {
	listRaw, err := e.runOne(ctx, porcelain.StashListArgs())
	if err != nil {
		return nil, err
	}
	provisional, err := porcelain.ParseStashList(listRaw, nil)
	if err != nil {
		return nil, err
	}

	subjects, err := e.resolveBaseSubjects(ctx, provisional)
	if err != nil {
		return nil, err
	}

	entries, err := porcelain.ParseStashList(listRaw, subjects)
	if err != nil {
		return nil, err
	}
	if entries == nil {
		entries = []porcelain.StashEntry{}
	}
	return entries, nil
}

// resolveStashEntry re-reads stash.list and returns the entry matching sha — the fresh read every
// stash.show/preflight.stashBranch call starts from (contract.ts's own
// "verifies... immediately before writing" convention applies equally to a preflight read: a stack
// reshuffle between an earlier stash.list and this call is exactly the race that convention exists
// to catch).
func (e *RepoEntry) resolveStashEntry(ctx context.Context, sha string) (porcelain.StashEntry, error) {
	entries, err := e.StashList(ctx)
	if err != nil {
		return porcelain.StashEntry{}, err
	}
	for _, entry := range entries {
		if entry.Sha == sha {
			return entry, nil
		}
	}
	return porcelain.StashEntry{}, ErrStashNotFound
}

// StashShowResult is stash.show's own wire result — structurally matches contract.ts's
// `{sha, changes: FileChange[]}` exactly.
type StashShowResult struct {
	SHA     string                 `json:"sha"`
	Changes []porcelain.FileChange `json:"changes"`
}

// StashShow is stash.show's own query: the same NameStatusArgs spawn commit.detail already uses,
// from the stash's own base to the stash commit itself, plus — when the stash has an
// untracked half — an ls-tree over the untracked helper commit's own tree, each path
// folded in as FileAdded (untracked content by definition has no "before").
func (e *RepoEntry) StashShow(ctx context.Context, sha string) (StashShowResult, error) {
	entry, err := e.resolveStashEntry(ctx, sha)
	if err != nil {
		return StashShowResult{}, err
	}

	var (
		changes        []porcelain.FileChange
		untrackedPaths []string
		g              errgroup.Group
	)
	g.Go(func() error {
		var ferr error
		changes, ferr = e.fileChanges(ctx, porcelain.NameStatusArgs(&entry.BaseSha, entry.Sha))
		return ferr
	})
	if entry.UntrackedSha != nil {
		g.Go(func() error {
			var uerr error
			untrackedPaths, uerr = e.stashUntrackedPaths(ctx, *entry.UntrackedSha)
			return uerr
		})
	}
	if err := g.Wait(); err != nil {
		return StashShowResult{}, err
	}

	for _, p := range untrackedPaths {
		changes = append(changes, porcelain.FileChange{Kind: porcelain.FileAdded, Path: p})
	}
	if changes == nil {
		changes = []porcelain.FileChange{}
	}
	return StashShowResult{SHA: sha, Changes: changes}, nil
}
