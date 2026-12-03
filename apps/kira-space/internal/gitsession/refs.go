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

// Refs is refs.list: cache-reading, dropped on refsChanged before the fan-out (entry.go's note). One value, not
// an LRU: a repository has one ref list.
func (e *RepoEntry) Refs(ctx context.Context) (RefsResult, error) {
	if cached, ok := e.refs.get(); ok {
		return cached, nil
	}
	// Read before the spawn: a ref change landing (and clearing this cache) while refsSnapshot is in flight must not
	// have its clear clobbered by this call's stale result.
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

// refsSnapshot is the always-fresh refs.list twin, never cached: pre-flight and the checkout write arm must
// see git's current state, not one predating a `git fetch --prune`.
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

	// %(HEAD) is authoritative on a branch and free (no third spawn). A detached or unborn HEAD is invisible to
	// for-each-ref, so those fall back to Head(ctx), which re-resolves via ResolveHead only if a ref change marked it stale.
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

// subtractOwnWorktree turns %(worktreepath), set for a branch checked out in any worktree including this one,
// into "checked out elsewhere": rows equal to ownRoot (both filepath.Clean'd, so a trailing separator cannot misfire) are omitted.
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

// resolvedCheckoutTarget is the {kind, name} gitpreflight.ClassifyCheckout expects, plus checkedOutIn for the fifth blocker.
type resolvedCheckoutTarget struct {
	Kind         string
	Name         string
	CheckedOutIn *string
}

// resolveCheckoutTarget resolves the wire's bare target against a fresh ref snapshot (never the cache): branches
// before tags before remote branches, so a local branch wins a same-name ambiguity.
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

// localNameForRemoteBranch picks the branch name switchCreateTrackingArgs creates ("origin/topic" gives "topic");
// duplicated from gitpreflight's stripRemotePrefix because that one is a label, this one an argv branch name.
func localNameForRemoteBranch(remoteBranchName string) string {
	if i := strings.IndexByte(remoteBranchName, '/'); i >= 0 {
		return remoteBranchName[i+1:]
	}
	return remoteBranchName
}
