package gitsession

import (
	"context"
	"errors"

	"golang.org/x/sync/errgroup"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
)

// ErrStashNotFound: a sha that names no stash entry (caller mistake or list-to-call race); gitrpc
// maps it to E_BAD_REQUEST.
var ErrStashNotFound = errors.New("gitsession: no stash entry matches this sha")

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

// resolveBaseSubjects resolves each distinct BaseSha to its commit subject in one batch spawn (%gs
// cannot name a parent's subject).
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

// StashList is deliberately uncached: mutating stash ops and preflight re-read it as their
// sha-verification race guard.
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

// resolveStashEntry re-reads stash.list for sha: the fresh read every
// stash.show/preflight.stashBranch starts from, catching a stack reshuffle since the list.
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

// StashShow is stash.show: commit.detail's NameStatusArgs spawn from the stash's base to its
// commit, plus untracked helper-commit files folded in as FileAdded (no "before").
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
