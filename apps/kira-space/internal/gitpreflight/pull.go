package gitpreflight

import "strings"

// PullStrategy mirrors @kira/git-ipc's own PullStrategy union verbatim.
type PullStrategy string

const (
	PullFFOnly PullStrategy = "ff-only"
	PullMerge  PullStrategy = "merge"
	PullRebase PullStrategy = "rebase"
)

// PullStrategySource mirrors @kira/git-ipc's own PullStrategySource union — where a resolved
// strategy came from, so the UI can say so before running it.
type PullStrategySource string

const (
	SourceExplicit     PullStrategySource = "explicit"
	SourceSetting      PullStrategySource = "setting"
	SourceBranchConfig PullStrategySource = "branchConfig"
	SourcePullConfig   PullStrategySource = "pullConfig"
	SourceDefault      PullStrategySource = "default"
)

// PullRoute mirrors @kira/git-ipc's own PullRoute — one member, P9's own autostash seam.
type PullRoute string

const RouteStashAndCarry PullRoute = "stashAndCarry"

// PullBlocker mirrors @kira/git-ipc's own PullBlocker — one member.
type PullBlocker string

const BlockerDirtyNonFastForward PullBlocker = "dirtyNonFastForward"

// PullPreflight mirrors @kira/git-ipc's own PullPreflight field for field (encoding rule).
type PullPreflight struct {
	Strategy PullStrategy       `json:"strategy"`
	Source   PullStrategySource `json:"source"`
	// RebaseMerges is own field: true only when Strategy is rebase, Source is
	// branchConfig/pullConfig, and the winning config key said "merges"/"m" -- see
	// ResolveRebaseMerges. Always emitted (result-field rule), false for every other source.
	RebaseMerges bool          `json:"rebaseMerges"`
	Upstream     *string       `json:"upstream"`
	Ahead        int           `json:"ahead"`
	Behind       int           `json:"behind"`
	Dirty        bool          `json:"dirty"`
	Routes       []PullRoute   `json:"routes"`
	Blockers     []PullBlocker `json:"blockers"`
}

// PullConfigValues is the strategy ladder's own raw (still git-syntax) values of the three config
// keys steps 3-5 read, all from one `git config --null --get-regexp` spawn (gitops.PullConfigArgs,
// F16). nil when that key is unset.
type PullConfigValues struct {
	// BranchRebase is `branch.<name>.rebase` — "true"/"false"/"interactive"/"merges".
	BranchRebase *string
	// PullRebase is `pull.rebase` — same value space as BranchRebase.
	PullRebase *string
	// PullFf is `pull.ff` — only "only" changes the resolution.
	PullFf *string
}

// MapRebaseValue maps a raw `branch.<name>.rebase`/`pull.rebase` config value onto a PullStrategy:
// true (and its own synonyms) or interactive/merges -> rebase, false (and its own synonyms) ->
// merge; anything else (including an unrecognised string, or nil) is not a decision this key makes,
// ok is false. Exported so ResolveRebaseMerges (below) can reuse the SAME precedence decision
// without duplicating this table. Before this fix, only the four exact strings
// "true"/"false"/"interactive"/"merges" were recognised, so e.g. `pull.rebase=yes` fell through to
// this key making no decision at all, silently landing on the ff-only default instead of rebasing
// as configured.
func MapRebaseValue(raw *string) (PullStrategy, bool) {
	if raw == nil {
		return "", false
	}
	switch strings.ToLower(*raw) {
	case "false", "no", "off", "0":
		return PullMerge, true
	case "true", "yes", "on", "1", "interactive", "i", "merges", "m":
		return PullRebase, true
	default:
		return "", false
	}
}

// WantsRebaseMerges reports whether raw (the SAME `branch.<name>.rebase`/`pull.rebase` value
// MapRebaseValue above already classified as PullRebase) specifically asked for `--rebase-merges`
// rather than a plain rebase: git's own "merges"/"m" shorthand preserves merge commits during
// the rebase instead of linearizing them away. Kept as its own function, not folded into
// MapRebaseValue's own return: PullStrategy's wire union stays exactly the three values
// @kira/git-ipc already declares (widening it to a fourth is a git-ipc contract change) — called
// only from ResolveRebaseMerges (below), which decides once, at preflight time, whether the
// winning ladder key said "merges" at all.
func WantsRebaseMerges(raw *string) bool {
	if raw == nil {
		return false
	}
	switch strings.ToLower(*raw) {
	case "merges", "m":
		return true
	default:
		return false
	}
}

// ResolveRebaseMerges reports whether a ladder result should rebase with --rebase-merges: only when
// config itself chose to rebase, and the winning key said "merges"/"m".
func ResolveRebaseMerges(strategy PullStrategy, source PullStrategySource, cfg PullConfigValues) bool {
	if strategy != PullRebase {
		return false
	}
	switch source {
	case SourceBranchConfig:
		return WantsRebaseMerges(cfg.BranchRebase)
	case SourcePullConfig:
		return WantsRebaseMerges(cfg.PullRebase)
	default:
		return false
	}
}

// ResolvePullStrategy is the six-step, first-match-wins ladder, ported from preflight/pull.ts's
// own resolvePullStrategy:
//  1. an explicit choice for this one invocation
//  2. settingStrategy, unless "auto" (or "")
//  3. branch.<name>.rebase
//  4. pull.rebase
//  5. pull.ff=only
//  6. fallback: ff-only
func ResolvePullStrategy(explicit *PullStrategy, settingStrategy string, cfg PullConfigValues) (PullStrategy, PullStrategySource) {
	if explicit != nil {
		return *explicit, SourceExplicit
	}
	if settingStrategy != "" && settingStrategy != "auto" {
		return PullStrategy(settingStrategy), SourceSetting
	}
	if s, ok := MapRebaseValue(cfg.BranchRebase); ok {
		return s, SourceBranchConfig
	}
	if s, ok := MapRebaseValue(cfg.PullRebase); ok {
		return s, SourcePullConfig
	}
	if cfg.PullFf != nil && *cfg.PullFf == "only" {
		return PullFFOnly, SourcePullConfig
	}
	return PullFFOnly, SourceDefault
}

// ClassifyPullInput is ClassifyPull's own input.
type ClassifyPullInput struct {
	Strategy      PullStrategy
	Source        PullStrategySource
	RebaseMerges  bool
	Upstream      *string
	Ahead, Behind int
	Dirty         bool
}

// ClassifyPull is the pull pre-flight, ported from preflight/pull.ts's own buildPullPreflight.
// `routes` carries `stashAndCarry` whenever any blocker exists (the only PullBlocker there is is
// dirtyNonFastForward, so "the only blocker is dirtyNonFastForward" reduces to "there is a blocker
// at all").
func ClassifyPull(in ClassifyPullInput) PullPreflight {
	diverged := in.Behind > 0 && in.Ahead > 0
	wouldRewriteHistory := in.Strategy != PullFFOnly && (diverged || in.Behind > 0)

	blockers := []PullBlocker{}
	if in.Dirty && wouldRewriteHistory {
		blockers = append(blockers, BlockerDirtyNonFastForward)
	}
	routes := []PullRoute{}
	if len(blockers) > 0 {
		routes = append(routes, RouteStashAndCarry)
	}

	return PullPreflight{
		Strategy: in.Strategy, Source: in.Source, RebaseMerges: in.RebaseMerges, Upstream: in.Upstream,
		Ahead: in.Ahead, Behind: in.Behind, Dirty: in.Dirty,
		Routes: routes, Blockers: blockers,
	}
}
