// Package porcelain holds git output parsers and argv builders, and the snapshot guarding the
// walk's --skip resume.
package porcelain

// CommitIdentity is a commit's author or committer, matching @kira/git-ipc; JSON tags matter in
// commit.detail.
type CommitIdentity struct {
	Name      string `json:"name"`
	Email     string `json:"email"`
	Timestamp int64  `json:"timestamp"` // unix seconds
}

// DecorationRefKind is DecorationRef's discriminant, mirroring @kira/git-ipc.
type DecorationRefKind string

const (
	DecorationBranch       DecorationRefKind = "branch"
	DecorationRemoteBranch DecorationRefKind = "remoteBranch"
	DecorationTag          DecorationRefKind = "tag"
	DecorationHead         DecorationRefKind = "head"
	DecorationStash        DecorationRefKind = "stash"
)

// DecorationRef is one `%D`-classified ref at a commit; Name is unused for "head", IsHead only for
// "branch", Index only for "stash".
type DecorationRef struct {
	Kind   DecorationRefKind `json:"kind"`
	Name   string            `json:"name,omitempty"`
	IsHead bool              `json:"isHead"`
	Index  int               `json:"index"`
}

// CommitRecord is one parsed `git log` record.
type CommitRecord struct {
	SHA        string
	Parents    []string // shas, in %P's own order
	Author     CommitIdentity
	Committer  CommitIdentity
	Decoration []DecorationRef
	Subject    string
}

// RangeSpec is a `<base>..<branch>` review range for WalkSpec; nothing sets it, the ranged walk is
// unsupported.
type RangeSpec struct {
	Base   string
	Branch string
}

// WalkSpec selects one walk's rev set, shared by the walk, count query and tail scan so all see the
// same commits.
type WalkSpec struct {
	// Scope is "all" or "head"; empty means "all".
	Scope string
	// Range, when non-nil, walks Base..Branch instead of Scope's rev set.
	Range *RangeSpec
	// StashShas/IncludeStash: the shared builder keeps the stash parameters; IncludeStash=false is
	// the "no stash rows" set.
	StashShas    []string
	IncludeStash bool
	// ExcludeStash adds `--exclude=refs/stash` (kiraSpace.stash.showInGraph off); set server-side
	// in gitrpc/graph.go.
	ExcludeStash bool
}
