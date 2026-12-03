// Package porcelain holds the git output parsers and argv builders: record splitting, the log format, decoration classification,
// ref/status/diff/stash parsing, and the ref snapshot guarding the paged walk's --skip resume.
package porcelain

// CommitIdentity is a commit's author or committer identity, matching @kira/git-ipc's CommitIdentity (contract.ts).
// JSON tags matter once commit.detail crosses this struct as JSON.
type CommitIdentity struct {
	Name      string `json:"name"`
	Email     string `json:"email"`
	Timestamp int64  `json:"timestamp"` // unix seconds
}

// DecorationRefKind is DecorationRef's discriminant, mirroring @kira/git-ipc's union.
type DecorationRefKind string

const (
	DecorationBranch       DecorationRefKind = "branch"
	DecorationRemoteBranch DecorationRefKind = "remoteBranch"
	DecorationTag          DecorationRefKind = "tag"
	DecorationHead         DecorationRefKind = "head"
	DecorationStash        DecorationRefKind = "stash"
)

// DecorationRef is one ref pointing at a commit, classified from `%D`, matching @kira/git-ipc's DecorationRef:
// Name is meaningless for "head", IsHead only for "branch", Index only for "stash".
type DecorationRef struct {
	Kind   DecorationRefKind `json:"kind"`
	Name   string            `json:"name,omitempty"`
	IsHead bool              `json:"isHead"`
	Index  int               `json:"index"`
}

// CommitRecord is one parsed `git log` record, consumed by the paged walk, the store and the packer.
type CommitRecord struct {
	SHA        string
	Parents    []string // shas, in %P's own order
	Author     CommitIdentity
	Committer  CommitIdentity
	Decoration []DecorationRef
	Subject    string
}

// RangeSpec is a two-dot `<base>..<branch>` review range carried by WalkSpec. Nothing sets it: the ranged walk is unsupported.
type RangeSpec struct {
	Base   string
	Branch string
}

// WalkSpec selects one walk's rev set, the single builder RevSetArgs/WalkArgs share across the paged walk, the remaining-count query
// and the tail scan (LogScanArgs) so all three see the same commits in the same order.
type WalkSpec struct {
	// Scope is "all" or "head" (the contract's graph.scope values); empty means "all", the server default.
	Scope string
	// Range, when non-nil, walks Base..Branch instead of Scope's rev set.
	Range *RangeSpec
	// StashShas/IncludeStash: WalkArgs is one builder shared by the walk, count and scan, so it keeps the stash parameters;
	// IncludeStash=false is the "no stash rows" rev set (`--all`, no extra shas).
	StashShas    []string
	IncludeStash bool
	// ExcludeStash: when true, RevSetArgs also emits `--exclude=refs/stash` (the "off" half of kiraSpace.stash.showInGraph).
	// Populated server-side in gitrpc/graph.go from stored settings; no wire change.
	ExcludeStash bool
}
