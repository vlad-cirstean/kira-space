package gitsession

import (
	"context"
	"errors"

	"golang.org/x/sync/errgroup"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
)

// ErrStashNotFound: a sha that no longer names a stash entry (caller mistake or a list-to-call race); gitrpc maps
// it to E_BAD_REQUEST (mapDetailError).
var ErrStashNotFound = errors.New("gitsession: no stash entry matches this sha")

// distinctBaseShas collects each distinct StashEntry.BaseSha in first-seen order: the set StashBaseSubjectArgs
// resolves in one batch spawn.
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

// resolveBaseSubjects resolves each distinct BaseSha to its commit subject (%gs cannot name a parent commit's
// subject) in one StashBaseSubjectArgs batch spawn, skipped when provisional has no base shas.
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

// StashList is deliberately uncached: every mutating stash op and preflight re-reads it right before acting
// as its sha-verification race guard; a stale value would be wrong, not imprecise.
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

// resolveStashEntry re-reads stash.list and returns the entry matching sha: the fresh read every
// stash.show/preflight.stashBranch starts from, since a stack reshuffle since an earlier list is the race the contract's verify-before-writing convention catches.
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

// StashShowResult is the stash.show wire result: `{sha, changes: FileChange[]}`.
type StashShowResult struct {
	SHA     string                 `json:"sha"`
	Changes []porcelain.FileChange `json:"changes"`
}

// StashShow is stash.show: the NameStatusArgs spawn commit.detail uses, from the stash's base to the stash commit,
// plus an ls-tree of the untracked helper commit's tree (when present) folded in as FileAdded: untracked content has no "before".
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
