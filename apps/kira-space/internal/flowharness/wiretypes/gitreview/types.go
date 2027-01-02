// Package gitreview is the test copy of the wire types of apps/kira-space/internal/gitreview.
package gitreview

type CommentAnchor string

type LineRange struct {
	Start int `json:"start"`
	End   int `json:"end"`
}

type Reason string

type Candidate struct {
	Ref    string `json:"ref"`
	Kind   string `json:"kind"`
	Reason Reason `json:"reason"`
}

type RangeState struct {
	Kind        string `json:"kind"`
	CommitCount *int   `json:"commitCount,omitempty"`
}

type BaseResolution struct {
	Branch     string      `json:"branch"`
	Base       *string     `json:"base"`
	Reason     Reason      `json:"reason"`
	Range      RangeState  `json:"range"`
	Candidates []Candidate `json:"candidates"`
}

const AuthorAgent = "agent"
const AuthorUser = "user"
const CommentKindChange = "change"
const CommentKindQuestion = "question"
const CommentStateOpen = "open"
const CommentStateAddressed = "addressed"
const MaxCommentBytes = 8192
const AnchorExact CommentAnchor = "exact"
const AnchorProjected CommentAnchor = "projected"
const AnchorRemoved CommentAnchor = "removed"
const AnchorStale CommentAnchor = "stale"
const AnchorUncommitted CommentAnchor = "uncommitted"
const ReasonUpstream Reason = "upstream"
const ReasonDefaultBranch Reason = "defaultBranch"
const ReasonOverride Reason = "override"
const ReasonNone Reason = "none"
const MaxSnapshotBytes = 1048576
const OriginCommit = "commit"
const OriginWorking = "working"
