package gitpreflight

import (
	"log/slog"
	"strings"
)

// ProtectedMatch is MatchProtectedBranch's result: the matched pattern, so a dialog can name it.
type ProtectedMatch struct {
	Pattern string
}

// MatchProtectedBranch matches a glob: `*` matches any run except `/`, the rest is literal; `**` is
// matched literally and warned once.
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

// matchProtectedGlob walks segments, not path.Match (different `[`/`?`/`\` semantics): `*` never
// crosses `/`, each pair uses two-pointer wildcard matching.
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

// matchSegmentGlob matches one segment; `*` is an ordinary wildcard since neither side has `/`.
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
	// ResolvedBranch is the upstream remote branch a force-push lands on, possibly not the local
	// name; the protected dialog must show it.
	ResolvedBranch string `json:"resolvedBranch"`
}

// ClassifyPushInput is ClassifyPush's input; the remote-tracking ref stands in for "upstream", and
// a missing or pruned one leaves Upstream and RemoteTip nil.
type ClassifyPushInput struct {
	Branch            string
	Upstream          *string
	Ahead, Behind     int
	RemoteTip         *string
	ProtectedBranches []string
}

// ClassifyPush classifies a push preflight.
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
		// in.Branch is already the resolved upstream remote branch, so surfacing it needs no new
		// resolve.
		ResolvedBranch: in.Branch,
	}
}
