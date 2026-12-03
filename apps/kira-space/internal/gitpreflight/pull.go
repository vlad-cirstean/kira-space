package gitpreflight

import "strings"

// PullStrategy mirrors @kira/git-ipc's PullStrategy union.
type PullStrategy string

const (
	PullFFOnly PullStrategy = "ff-only"
	PullMerge  PullStrategy = "merge"
	PullRebase PullStrategy = "rebase"
)

// PullStrategySource mirrors @kira/git-ipc's PullStrategySource: where a resolved strategy came
// from.
type PullStrategySource string

const (
	SourceExplicit     PullStrategySource = "explicit"
	SourceSetting      PullStrategySource = "setting"
	SourceBranchConfig PullStrategySource = "branchConfig"
	SourcePullConfig   PullStrategySource = "pullConfig"
	SourceDefault      PullStrategySource = "default"
)

// PullRoute mirrors @kira/git-ipc's PullRoute: one member, the autostash seam.
type PullRoute string

const RouteStashAndCarry PullRoute = "stashAndCarry"

// PullBlocker mirrors @kira/git-ipc's PullBlocker: one member.
type PullBlocker string

const BlockerDirtyNonFastForward PullBlocker = "dirtyNonFastForward"

// PullPreflight mirrors @kira/git-ipc's PullPreflight field for field.
type PullPreflight struct {
	Strategy PullStrategy       `json:"strategy"`
	Source   PullStrategySource `json:"source"`
	// RebaseMerges is true only for a rebase from branchConfig or pullConfig whose winning key said
	// "merges"/"m".
	RebaseMerges bool          `json:"rebaseMerges"`
	Upstream     *string       `json:"upstream"`
	Ahead        int           `json:"ahead"`
	Behind       int           `json:"behind"`
	Dirty        bool          `json:"dirty"`
	Routes       []PullRoute   `json:"routes"`
	Blockers     []PullBlocker `json:"blockers"`
}

// PullConfigValues holds the raw values of the three config keys steps 3-5 read, from one `git
// config` spawn; nil is unset.
type PullConfigValues struct {
	// BranchRebase is `branch.<name>.rebase` — "true"/"false"/"interactive"/"merges".
	BranchRebase *string
	// PullRebase is `pull.rebase` — same value space as BranchRebase.
	PullRebase *string
	// PullFf is `pull.ff` — only "only" changes the resolution.
	PullFf *string
}

// MapRebaseValue maps a `branch.<name>.rebase` or `pull.rebase` value to a PullStrategy; ok is
// false for no decision.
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

// WantsRebaseMerges reports whether a PullRebase raw value asked for `--rebase-merges`; kept apart
// so PullStrategy stays a three-value union.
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

// ResolveRebaseMerges reports whether config chose rebase with a "merges"/"m" key.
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

// ResolvePullStrategy picks the first match of this ladder:
//  1. an explicit choice for this invocation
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

// ClassifyPullInput is ClassifyPull's input.
type ClassifyPullInput struct {
	Strategy      PullStrategy
	Source        PullStrategySource
	RebaseMerges  bool
	Upstream      *string
	Ahead, Behind int
	Dirty         bool
}

// ClassifyPull routes `stashAndCarry` whenever a blocker exists; dirtyNonFastForward is the only
// one.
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
