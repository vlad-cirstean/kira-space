// Package gitreview is branch review's base-resolution policy: a pure classifier over a for-each-ref snapshot, no I/O
// (gitsession.RepoEntry.ResolveReviewBase fetches the snapshot). It imports only gitclient/porcelain and stdlib.
package gitreview

import "github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"

// Reason mirrors @kira/git-ipc's own BaseResolutionReason.
type Reason string

const (
	// ReasonUpstream is step 1: the branch's upstream, and it names a different branch.
	ReasonUpstream Reason = "upstream"
	// ReasonDefaultBranch is step 2: origin/HEAD, or the first existing baseCandidates member.
	ReasonDefaultBranch Reason = "defaultBranch"
	// ReasonOverride: the user picked it from the header picker; gitsession substitutes it for an explicit base, ResolveBase never returns it.
	ReasonOverride Reason = "override"
	// ReasonNone is step 3: nothing detected. Base is nil and no walk is opened.
	ReasonNone Reason = "none"
)

// Candidate is one entry in the header picker's shortlist (@kira/git-ipc BaseCandidate). Reason is never ReasonOverride or ReasonNone:
// a candidate is detected from the snapshot, not chosen.
type Candidate struct {
	Ref    string `json:"ref"`
	Kind   string `json:"kind"` // porcelain.RefRow.Kind: "branch" | "remoteBranch"
	Reason Reason `json:"reason"`
}

// RangeState is contract.ts's ReviewRangeState union. CommitCount is present only for "ready" (G4 absent-vs-null rule), as omitempty on a *int gives.
type RangeState struct {
	Kind        string `json:"kind"` // "ready" | "empty" | "unrelated" | "ask"
	CommitCount *int   `json:"commitCount,omitempty"`
}

// BaseResolution is @kira/git-ipc's BaseResolution, field for field.
type BaseResolution struct {
	Branch string `json:"branch"`
	// Base is present-and-null when Reason == ReasonNone — never omitted.
	Base       *string     `json:"base"`
	Reason     Reason      `json:"reason"`
	Range      RangeState  `json:"range"`
	Candidates []Candidate `json:"candidates"` // never nil — an empty list marshals as []
}

// Input is ResolveBase's parameter object (upstream ResolveBaseInput).
type Input struct {
	// Branch is the branch under review; step 1 reads its Upstream, ShortName and IsHead.
	Branch                   porcelain.RefRow
	Branches, RemoteBranches []porcelain.RefRow
	// OriginHead is `git symbolic-ref --short refs/remotes/origin/HEAD`, or "" when unset (probe P1: absent or dangling is not set, not an error).
	OriginHead string
	// Candidates is kiraSpace.review.baseCandidates, in configured order.
	Candidates []string
}

// Core is ResolveBase's result, the part this pure function answers (range walkability needs two git spawns gitsession runs).
type Core struct {
	// Base is nil iff Reason == ReasonNone.
	Base       *string
	Reason     Reason
	Candidates []Candidate
}

// DefaultBaseCandidates mirrors the kiraSpace.review.baseCandidates default, the fallback for a raw socket client with no settings snapshot.
var DefaultBaseCandidates = []string{"main", "master"}

// bareUpstreamName strips every namespace prefix and the remote name: "refs/heads/main" is "main", "refs/remotes/origin/develop" is "develop".
// It is the comparison name checked against branch.ShortName.
func bareUpstreamName(upstream string) string {
	const headsPrefix = "refs/heads/"
	if len(upstream) > len(headsPrefix) && upstream[:len(headsPrefix)] == headsPrefix {
		return upstream[len(headsPrefix):]
	}
	const remotesPrefix = "refs/remotes/"
	if len(upstream) > len(remotesPrefix) && upstream[:len(remotesPrefix)] == remotesPrefix {
		rest := upstream[len(remotesPrefix):]
		for i := 0; i < len(rest); i++ {
			if rest[i] == '/' {
				return rest[i+1:]
			}
		}
	}
	return upstream
}

// upstreamRefShortName strips only the namespace prefix, keeping the remote: "refs/remotes/origin/develop" is "origin/develop", RefRow.ShortName's
// convention, so the result looks up in branches/remoteBranches and goes to merge-base/rev-list verbatim as base.
func upstreamRefShortName(upstream string) string {
	const headsPrefix = "refs/heads/"
	if len(upstream) > len(headsPrefix) && upstream[:len(headsPrefix)] == headsPrefix {
		return upstream[len(headsPrefix):]
	}
	const remotesPrefix = "refs/remotes/"
	if len(upstream) > len(remotesPrefix) && upstream[:len(remotesPrefix)] == remotesPrefix {
		return upstream[len(remotesPrefix):]
	}
	return upstream
}

func findRef(branches, remoteBranches []porcelain.RefRow, shortName string) (porcelain.RefRow, bool) {
	for _, r := range branches {
		if r.ShortName == shortName {
			return r, true
		}
	}
	for _, r := range remoteBranches {
		if r.ShortName == shortName {
			return r, true
		}
	}
	return porcelain.RefRow{}, false
}

// ResolveBase follows upstream's core/src/model/review.ts:
//
//  1. The branch's upstream, when it names a different branch and resolves to a real ref in this
//     snapshot (a pruned "gone" upstream falls through).
//  2. OriginHead, if it resolves; else the first Candidates member that does.
//  3. Neither: Base nil, Reason ReasonNone.
//
// The candidate shortlist is built in the same pass (see collectCandidates).
func ResolveBase(in Input) Core {
	base, reason, upstreamRef, upstreamFound := resolveBaseRef(in)
	candidates := collectCandidates(in, upstreamRef, upstreamFound)
	return Core{Base: base, Reason: reason, Candidates: candidates}
}

// resolveBaseRef is ResolveBase's steps 1-3. It also returns the resolved upstream ref (found or not) so collectCandidates reuses it.
func resolveBaseRef(in Input) (base *string, reason Reason, upstreamRef porcelain.RefRow, upstreamFound bool) {
	var upstreamShort, upstreamBareName string
	var hasUpstream bool
	if in.Branch.Upstream != nil {
		hasUpstream = true
		upstreamShort = upstreamRefShortName(*in.Branch.Upstream)
		upstreamBareName = bareUpstreamName(*in.Branch.Upstream)
	}
	if hasUpstream {
		upstreamRef, upstreamFound = findRef(in.Branches, in.RemoteBranches, upstreamShort)
	}

	if upstreamFound && upstreamBareName != in.Branch.ShortName {
		b := upstreamShort
		return &b, ReasonUpstream, upstreamRef, upstreamFound
	}

	if in.OriginHead != "" {
		if _, ok := findRef(in.Branches, in.RemoteBranches, in.OriginHead); ok {
			h := in.OriginHead
			return &h, ReasonDefaultBranch, upstreamRef, upstreamFound
		}
	}
	for _, c := range in.Candidates {
		if _, ok := findRef(in.Branches, in.RemoteBranches, c); ok {
			cc := c
			return &cc, ReasonDefaultBranch, upstreamRef, upstreamFound
		}
	}
	return nil, ReasonNone, upstreamRef, upstreamFound
}

// collectCandidates builds the picker shortlist in order: upstream (even if rejected as same-named: origin/feature-x may be wanted as its own
// base), OriginHead, each existing Candidates member in configured order, the current HEAD branch if absent. First reason wins per ref.
func collectCandidates(in Input, upstreamRef porcelain.RefRow, upstreamFound bool) []Candidate {
	candidates := []Candidate{}
	seen := make(map[string]bool)
	push := func(ref, kind string, r Reason) {
		if seen[ref] {
			return
		}
		seen[ref] = true
		candidates = append(candidates, Candidate{Ref: ref, Kind: kind, Reason: r})
	}

	if upstreamFound {
		push(upstreamRef.ShortName, upstreamRef.Kind, ReasonUpstream)
	}
	if in.OriginHead != "" {
		if r, ok := findRef(in.Branches, in.RemoteBranches, in.OriginHead); ok {
			push(in.OriginHead, r.Kind, ReasonDefaultBranch)
		}
	}
	for _, c := range in.Candidates {
		if r, ok := findRef(in.Branches, in.RemoteBranches, c); ok {
			push(c, r.Kind, ReasonDefaultBranch)
		}
	}
	for _, r := range in.Branches {
		if r.IsHead {
			push(r.ShortName, r.Kind, ReasonDefaultBranch)
			break
		}
	}
	return candidates
}
