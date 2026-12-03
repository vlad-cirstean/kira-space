package model

import (
	"fmt"
	"slices"
	"time"

	"github.com/kirathecat/kira-studio/internal/appsettings"
)

// Every leaf is an ordinary per-repository fact.
type GitRepoSettings struct {
	GraphPageSize         int      `json:"graphPageSize"`
	GraphScope            string   `json:"graphScope"`
	StashShowInGraph      bool     `json:"stashShowInGraph"`
	StashIncludeUntracked bool     `json:"stashIncludeUntracked"`
	ReviewBaseCandidates  []string `json:"reviewBaseCandidates"`
	PullStrategy          string   `json:"pullStrategy"`
	// GitHostProvider: "auto" (detect from origin), "off" (lookups answer {kind:'disabled'}) or a
	// provider id; unknown acts as auto.
	GitHostProvider string `json:"gitHostProvider"`
	// WorktreePrepareScript (kiraSpace.worktree.prepareScript) is one command-line string, never a
	// path or argv array.
	WorktreePrepareScript string `json:"worktreePrepareScript"`
	// WorktreePrepareRun runs a Run-module script instead; repo file only, not on the git-ui wire.
	WorktreePrepareRun *ScriptRef `json:"worktreePrepareRun,omitempty"`
	// WorktreePrepareTimeout is the script's per-repo hard cap: a Go duration, default 15m, max 2h.
	WorktreePrepareTimeout string `json:"worktreePrepareTimeout"`
	// "" means no suggestion beyond the dialog's own basename default.
	WorktreeBasePath string `json:"worktreeBasePath"`
	// CheckoutAutoStash is client-side only: true re-issues a blocked checkout with autoStash;
	// default true.
	CheckoutAutoStash bool `json:"checkoutAutoStash"`
}

// DefaultGitRepoSettings mirrors packages/git-core/src/settings/schema.ts's own SETTINGS defaults
// for the seven keys that moved here.
func DefaultGitRepoSettings() GitRepoSettings {
	return GitRepoSettings{
		GraphPageSize:          5000,
		GraphScope:             "all",
		StashShowInGraph:       true,
		StashIncludeUntracked:  false,
		ReviewBaseCandidates:   []string{"main", "master"},
		PullStrategy:           "auto",
		GitHostProvider:        "auto",
		WorktreePrepareScript:  "",
		WorktreePrepareTimeout: DefaultPrepareTimeout,
		WorktreeBasePath:       "",
		CheckoutAutoStash:      true,
	}
}

// GitRepoSettingsPatch mirrors GitRepoSettings with every leaf optional, present only when changing
// it.
type GitRepoSettingsPatch struct {
	GraphPageSize         *int      `json:"graphPageSize,omitempty"`
	GraphScope            *string   `json:"graphScope,omitempty"`
	StashShowInGraph      *bool     `json:"stashShowInGraph,omitempty"`
	StashIncludeUntracked *bool     `json:"stashIncludeUntracked,omitempty"`
	ReviewBaseCandidates  *[]string `json:"reviewBaseCandidates,omitempty"`
	PullStrategy          *string   `json:"pullStrategy,omitempty"`
	GitHostProvider       *string   `json:"gitHostProvider,omitempty"`
	// WorktreePrepareScript/WorktreeBasePath: the two new leaves.
	WorktreePrepareScript *string `json:"worktreePrepareScript,omitempty"`
	WorktreeBasePath      *string `json:"worktreeBasePath,omitempty"`
	// WorktreePrepareTimeout is a Go duration.
	WorktreePrepareTimeout *string `json:"worktreePrepareTimeout,omitempty"`
	// CheckoutAutoStash: eleventh leaf.
	CheckoutAutoStash *bool `json:"checkoutAutoStash,omitempty"`
}

// DefaultPrepareTimeout is WorktreePrepareTimeout's default; MaxPrepareTimeout its ceiling.
const (
	DefaultPrepareTimeout = "15m"
	MaxPrepareTimeout     = 2 * time.Hour
)

// ParsePrepareTimeout parses a stored or patched timeout: a positive Go duration up to
// MaxPrepareTimeout.
func ParsePrepareTimeout(v string) (time.Duration, error) {
	d, err := time.ParseDuration(v)
	if err != nil {
		return 0, fmt.Errorf("worktreePrepareTimeout: invalid duration %q", v)
	}
	if d <= 0 || d > MaxPrepareTimeout {
		return 0, fmt.Errorf("worktreePrepareTimeout: %q must be above 0 and at most %s", v, MaxPrepareTimeout)
	}
	return d, nil
}

// GraphScopes mirrors schema.ts's kiraSpace.graph.scope enum.
var GraphScopes = []string{"all", "head"}

// PullStrategies mirrors schema.ts's kiraSpace.pull.strategy enum.
var PullStrategies = []string{"auto", "ff-only", "merge", "rebase"}

// GraphPageSizeMin and GraphPageSizeMax mirror schema.ts's kiraSpace.graph.pageSize bounds.
const (
	GraphPageSizeMin = 100
	GraphPageSizeMax = 50000
)

// ValidGraphScope reports whether v is in GraphScopes.
func ValidGraphScope(v string) bool { return slices.Contains(GraphScopes, v) }

// ValidPullStrategy reports whether v is in PullStrategies.
func ValidPullStrategy(v string) bool { return slices.Contains(PullStrategies, v) }

var validGraphPageSize = appsettings.InRange(GraphPageSizeMin, GraphPageSizeMax)

// Validate checks each patched leaf against schema.ts's bounds, naming the offending leaf in the
// error.
func (p GitRepoSettingsPatch) Validate() error {
	if p.GraphPageSize != nil && !validGraphPageSize(*p.GraphPageSize) {
		return fmt.Errorf("model: graphPageSize: out of range value %d", *p.GraphPageSize)
	}
	if p.GraphScope != nil && !ValidGraphScope(*p.GraphScope) {
		return fmt.Errorf("model: graphScope: invalid value %q", *p.GraphScope)
	}
	if p.PullStrategy != nil && !ValidPullStrategy(*p.PullStrategy) {
		return fmt.Errorf("model: pullStrategy: invalid value %q", *p.PullStrategy)
	}
	if p.GitHostProvider != nil {
		if v := *p.GitHostProvider; v != "auto" && v != "off" && !appsettings.ValidProviderID(v) {
			return fmt.Errorf("model: gitHostProvider: invalid value %q", v)
		}
	}
	if p.WorktreePrepareTimeout != nil {
		if _, err := ParsePrepareTimeout(*p.WorktreePrepareTimeout); err != nil {
			return fmt.Errorf("model: %w", err)
		}
	}
	return nil
}
