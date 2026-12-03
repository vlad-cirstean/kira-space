package gitsession

import (
	"context"
	"path/filepath"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
)

// RefsResult mirrors @kira/git-ipc's refs.list result shape.
type RefsResult struct {
	Branches       []porcelain.RefRow  `json:"branches"`
	RemoteBranches []porcelain.RefRow  `json:"remoteBranches"`
	Tags           []porcelain.RefRow  `json:"tags"`
	Head           gitclient.HeadState `json:"head"`
}

// Refs is refs.list: cache-reading, dropped on refsChanged before the fan-out; one value, not an
// LRU.
func (e *RepoEntry) Refs(ctx context.Context) (RefsResult, error) {
	if cached, ok := e.refs.get(); ok {
		return cached, nil
	}
	// Read before the spawn so a mid-flight ref change's clear is not clobbered by this stale
	// result.
	gen := e.cacheGeneration()
	result, err := e.refsSnapshot(ctx)
	if err != nil {
		return RefsResult{}, err
	}
	if e.cacheGeneration() == gen {
		e.refs.set(result)
	}
	return result, nil
}

// refsSnapshot is the uncached refs.list twin: preflight and checkout must not see state predating
// a `git fetch --prune`.
func (e *RepoEntry) refsSnapshot(ctx context.Context) (RefsResult, error) {
	gen := e.cacheGeneration()
	headsRaw, err := e.runOne(ctx, porcelain.HeadsRefsArgs())
	if err != nil {
		return RefsResult{}, err
	}
	headsRows, err := porcelain.ParseRefRows(headsRaw, false)
	if err != nil {
		return RefsResult{}, err
	}

	tagsRaw, err := e.runOne(ctx, porcelain.TagRefsArgs())
	if err != nil {
		return RefsResult{}, err
	}
	tags, err := porcelain.ParseRefRows(tagsRaw, true)
	if err != nil {
		return RefsResult{}, err
	}

	branches := []porcelain.RefRow{}
	remoteBranches := []porcelain.RefRow{}
	var headBranch *porcelain.RefRow
	for i := range headsRows {
		r := headsRows[i]
		switch r.Kind {
		case "branch":
			branches = append(branches, r)
			if r.IsHead {
				hb := r
				headBranch = &hb
			}
		case "remoteBranch":
			remoteBranches = append(remoteBranches, r)
		}
	}
	if tags == nil {
		tags = []porcelain.RefRow{}
	}

	branches = subtractOwnWorktree(branches, e.Summary.Root)
	remoteBranches = subtractOwnWorktree(remoteBranches, e.Summary.Root)

	// %(HEAD) is authoritative on a branch and free; a detached or unborn HEAD is invisible to
	// for-each-ref, so Head(ctx) resolves it.
	var head gitclient.HeadState
	if headBranch != nil {
		head = gitclient.HeadState{Kind: "branch", Name: headBranch.ShortName}
		if e.cacheGeneration() == gen {
			e.setHead(head)
		}
	} else {
		head, err = e.Head(ctx)
		if err != nil {
			return RefsResult{}, err
		}
	}

	return RefsResult{Branches: branches, RemoteBranches: remoteBranches, Tags: tags, Head: head}, nil
}

// subtractOwnWorktree omits rows whose %(worktreepath) equals ownRoot (both Clean'd), so own
// worktree does not read as "checked out elsewhere".
func subtractOwnWorktree(rows []porcelain.RefRow, ownRoot string) []porcelain.RefRow {
	root := filepath.Clean(ownRoot)
	out := make([]porcelain.RefRow, len(rows))
	for i, r := range rows {
		if r.CheckedOutIn != nil && filepath.Clean(*r.CheckedOutIn) == root {
			r.CheckedOutIn = nil
		}
		out[i] = r
	}
	return out
}

// resolvedCheckoutTarget is gitpreflight.ClassifyCheckout's {kind, name} plus checkedOutIn.
type resolvedCheckoutTarget struct {
	Kind         string
	Name         string
	CheckedOutIn *string
}

// resolveCheckoutTarget resolves a bare target against a fresh snapshot: branches, then tags, then
// remote branches, so a local branch wins.
func resolveCheckoutTarget(snapshot RefsResult, target string) resolvedCheckoutTarget {
	for _, r := range snapshot.Branches {
		if r.ShortName == target {
			return resolvedCheckoutTarget{Kind: "branch", Name: r.ShortName, CheckedOutIn: r.CheckedOutIn}
		}
	}
	for _, r := range snapshot.Tags {
		if r.ShortName == target {
			return resolvedCheckoutTarget{Kind: "tag", Name: r.ShortName}
		}
	}
	for _, r := range snapshot.RemoteBranches {
		if r.ShortName == target {
			return resolvedCheckoutTarget{Kind: "remoteBranch", Name: r.ShortName}
		}
	}
	return resolvedCheckoutTarget{Kind: "sha", Name: target}
}

// localNameForRemoteBranch picks the created branch name ("origin/topic" gives "topic"); duplicates
// gitpreflight's stripRemotePrefix, a label not argv name.
func localNameForRemoteBranch(remoteBranchName string) string {
	if i := strings.IndexByte(remoteBranchName, '/'); i >= 0 {
		return remoteBranchName[i+1:]
	}
	return remoteBranchName
}
