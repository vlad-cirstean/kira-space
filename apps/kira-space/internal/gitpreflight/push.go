package gitpreflight

import (
	"log/slog"
	"strings"
)

// ProtectedMatch is MatchProtectedBranch's result: the matched pattern, never a bare bool, so a dialog can say "release/1.2 matches your protected pattern release/*".
type ProtectedMatch struct {
	Pattern string
}

// MatchProtectedBranch is the glob matcher of model/protectedBranch.ts: `*` matches any run except `/` (`release/*` covers `release/1.2`, not `release/1.2/hotfix`);
// the rest is literal. `**` is unsupported: matched literally and warned once (the setting is server-owned).
func MatchProtectedBranch(branch string, patterns []string) *ProtectedMatch {
	for _, pattern := range patterns {
		if strings.Contains(pattern, "**") {
			slog.Warn("gitpreflight: protected-branch pattern uses an unsupported '**' glob; matched literally",
				"scope", "gitpreflight", "pattern", pattern)
			if branch == pattern {
				return &ProtectedMatch{Pattern: pattern}
			}
			continue
		}
		if matchProtectedGlob(branch, pattern) {
			return &ProtectedMatch{Pattern: pattern}
		}
	}
	return nil
}

// matchProtectedGlob is a segment walk, not path.Match (different `[`/`?`/`\` semantics): branch and
// pattern split on `/` (`*` never crosses it), then each pair uses the two-pointer wildcard algorithm.
func matchProtectedGlob(branch, pattern string) bool {
	branchSegs := strings.Split(branch, "/")
	patternSegs := strings.Split(pattern, "/")
	if len(branchSegs) != len(patternSegs) {
		return false
	}
	for i := range branchSegs {
		if !matchSegmentGlob(branchSegs[i], patternSegs[i]) {
			return false
		}
	}
	return true
}

// matchSegmentGlob matches one path segment against one pattern segment; `*` is an ordinary wildcard here since neither side contains `/`.
func matchSegmentGlob(s, pattern string) bool {
	si, pi := 0, 0
	starIdx, starMatch := -1, 0
	for si < len(s) {
		switch {
		case pi < len(pattern) && pattern[pi] == s[si]:
			si++
			pi++
		case pi < len(pattern) && pattern[pi] == '*':
			starIdx = pi
			starMatch = si
			pi++
		case starIdx != -1:
			pi = starIdx + 1
			starMatch++
			si = starMatch
		default:
			return false
		}
	}
	for pi < len(pattern) && pattern[pi] == '*' {
		pi++
	}
	return pi == len(pattern)
}

// PushPreflight mirrors @kira/git-ipc's PushPreflight field for field.
type PushPreflight struct {
	Upstream         *string `json:"upstream"`
	WouldSetUpstream bool    `json:"wouldSetUpstream"`
	Ahead            int     `json:"ahead"`
	Behind           int     `json:"behind"`
	RemoteTip        *string `json:"remoteTip"`
	ProtectedBy      *string `json:"protectedBy"`
	FastForward      bool    `json:"fastForward"`
	// ResolvedBranch is the upstream remote branch a force-push lands on (gitsession.resolveUpstreamRemoteBranch), which can differ from the local name.
	// The protected force-push dialog must gate on and show it, or the user cannot type what ConfirmToken requires.
	ResolvedBranch string `json:"resolvedBranch"`
}

// ClassifyPushInput is ClassifyPush's input, gathered by gitsession. The remote-tracking ref's existence and sha stand in for "upstream": a branch with no upstream,
// or a pruned remote-tracking ref, is common, and both leave Upstream and RemoteTip nil.
type ClassifyPushInput struct {
	Branch            string
	Upstream          *string
	Ahead, Behind     int
	RemoteTip         *string
	ProtectedBranches []string
}

// ClassifyPush is preflight/push.ts's classifyPush.
func ClassifyPush(in ClassifyPushInput) PushPreflight {
	var protectedBy *string
	if match := MatchProtectedBranch(in.Branch, in.ProtectedBranches); match != nil {
		p := match.Pattern
		protectedBy = &p
	}
	return PushPreflight{
		Upstream: in.Upstream, WouldSetUpstream: in.Upstream == nil,
		Ahead: in.Ahead, Behind: in.Behind, RemoteTip: in.RemoteTip,
		ProtectedBy: protectedBy, FastForward: in.Behind == 0,
		// in.Branch is already the resolved upstream remote branch (gitsession.PushPreflight passes remoteBranch for this protectedBy match), so surfacing it needs no new resolve.
		ResolvedBranch: in.Branch,
	}
}
