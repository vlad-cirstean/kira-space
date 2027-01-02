// Package githost is the test copy of the wire types of apps/kira-space/internal/githost.
package githost

import (
	"time"
)

type LineComment struct {
	Path      string
	Start     int
	End       int
	EndColumn int
	CommitSHA string
	Body      string
}

type Repo struct {
	Host  string
	Owner string
	Name  string
}

type ChangeRequest struct {
	Number         int    `json:"number"`
	Title          string `json:"title"`
	URL            string `json:"url"`
	State          string `json:"state"`
	HeadRef        string `json:"headRef"`
	HeadSha        string `json:"headSha"`
	HeadOwner      string `json:"headOwner"`
	BaseRef        string `json:"baseRef"`
	UpdatedAt      int64  `json:"updatedAt"`
	NodeID         string `json:"nodeId,omitempty"`
	Draft          bool   `json:"draft,omitempty"`
	ReviewDecision string `json:"reviewDecision,omitempty"`
	ChecksState    string `json:"checksState,omitempty"`
	Mergeable      string `json:"mergeable,omitempty"`
	AutoMerge      bool   `json:"autoMerge,omitempty"`
	Comments       *int   `json:"comments,omitempty"`
	Reviews        *int   `json:"reviews,omitempty"`
}

type Link struct {
	Provider string `json:"provider"`
	Kind     string `json:"kind"`
	Ref      string `json:"ref"`
}

type Review struct {
	Event     string
	Body      string
	CommitSHA string
}

type ReviewTarget struct {
	Title   string
	State   string
	HeadSha string
	Author  string
}

type ChangeRequestPage struct {
	Items     []ChangeRequest
	EndCursor string
	HasNext   bool
	RateLimit RateLimit
}

type RateLimit struct {
	Remaining int
	ResetAt   time.Time
}

type Terms struct {
	Label              string `json:"label"`
	ChangeRequest      string `json:"changeRequest"`
	ChangeRequestNoun  string `json:"changeRequestNoun"`
	ChangeRequestShort string `json:"changeRequestShort"`
	CLI                string `json:"cli"`
}

type Info struct {
	ID string `json:"id"`
	Terms
}

type Providers struct {
	Providers []Info `json:"providers"`
}

const MergeableYes = "mergeable"
const MergeableConflict = "conflicting"
const KindOK = "ok"
const KindNotFound = "notFound"
const KindUnauthenticated = "unauthenticated"
const KindForbidden = "forbidden"
const LinkChangeRequest = "changeRequest"
const LinkIssue = "issue"
const ReviewApprove = "approve"
const ReviewComment = "comment"
const ReviewRequestChanges = "requestChanges"
const MaxHostCommentBytes = 65536
const SettingAuto = "auto"
const SettingOff = "off"
