// Package githost is the provider-neutral contract for a repository's code host.
package githost

import (
	"context"
	"net/url"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/clisetup"
)

// Repo is one hosted repository; Owner may be a nested group path.
type Repo struct{ Host, Owner, Name string }

// ChangeRequest is one pull or merge request.
type ChangeRequest struct {
	Number  int    `json:"number"`
	Title   string `json:"title"`
	URL     string `json:"url"`
	State   string `json:"state"`
	HeadRef string `json:"headRef"`
	HeadSha string `json:"headSha"`
	// HeadOwner owns the repo HeadRef lives in; "" if gone.
	HeadOwner string `json:"headOwner"`
	BaseRef   string `json:"baseRef"`
	UpdatedAt int64  `json:"updatedAt"` // Unix milliseconds.
	// NodeID is the host's opaque id for batched refreshes.
	NodeID string `json:"nodeId,omitempty"`
	Draft  bool   `json:"draft,omitempty"`
	// ReviewDecision is "" | APPROVED | CHANGES_REQUESTED | REVIEW_REQUIRED.
	ReviewDecision string `json:"reviewDecision,omitempty"`
	// ChecksState is "" | SUCCESS | FAILURE | PENDING | ERROR | EXPECTED.
	ChecksState string `json:"checksState,omitempty"`
	// CommentCount counts conversation comments and reviews; nil when unknown.
	CommentCount *int     `json:"commentCount,omitempty"`
	Assignees    []string `json:"assignees,omitempty"`
	// Mergeable is MergeableYes | MergeableConflict | "".
	Mergeable string `json:"mergeable,omitempty"`
	AutoMerge bool   `json:"autoMerge,omitempty"`
}

// Mergeable values.
const (
	MergeableYes      = "mergeable"
	MergeableConflict = "conflicting"
)

// Status kinds.
const (
	KindOK              = "ok"
	KindNotFound        = "notFound"
	KindUnauthenticated = "unauthenticated"
	KindForbidden       = "forbidden"
)

// Status is a host call's actionability.
type Status struct {
	Kind    string `json:"kind"`
	Path    string `json:"path,omitempty"`
	Version string `json:"version,omitempty"`
	Host    string `json:"host,omitempty"`
	Account string `json:"account,omitempty"`
	// Site is the CLI's account scope, for hosts that sign in per organization.
	Site   string   `json:"site,omitempty"`
	Probed []string `json:"probed,omitempty"`
	Reason string   `json:"reason,omitempty"`
	// RateLimited arms the per-repo breaker.
	RateLimited bool `json:"-"`
	// ResetAt is when a rate limited call may retry; zero if unknown.
	ResetAt time.Time `json:"-"`
	Gone    bool      `json:"-"`
}

func (s Status) OK() bool { return s.Kind == KindOK }

// Link is a pasted link a provider recognised.
type Link struct {
	Provider string `json:"provider"`
	Kind     string `json:"kind"` // "changeRequest" | "issue"
	Ref      string `json:"ref"`  // display ref
}

// Link kinds.
const (
	LinkChangeRequest = "changeRequest"
	LinkIssue         = "issue"
)

// Provider is one code host.
type Provider interface {
	// ID is the setting value, e.g. "github".
	ID() string
	Terms() Terms
	Remotes
	Auth
	ChangeRequests
	URLs
}

// Remotes is repository and remote identity.
type Remotes interface {
	ParseRemote(remoteURL string) (Repo, bool)
	// Claims reports whether host belongs to this provider.
	Claims(ctx context.Context, host string) bool
}

// Auth is the host account the user is signed in as; the provider owns the credentials.
type Auth interface {
	// Status is whether the CLI can act on r: installed and signed in.
	Status(ctx context.Context, r Repo) Status
	// Account is the signed-in login for r's scope; "" if unknown.
	Account(ctx context.Context, r Repo) string
}

// ChangeRequests reads pull or merge requests; failure goes in Status.
type ChangeRequests interface {
	ForCommit(ctx context.Context, r Repo, sha string) ([]ChangeRequest, Status)
	// ForBranch includes closed ones, newest first.
	ForBranch(ctx context.Context, r Repo, branch string) ([]ChangeRequest, Status)
	Open(ctx context.Context, r Repo) ([]ChangeRequest, Status)
}

// URLs builds and checks browser links, composed server-side only.
type URLs interface {
	ChangeRequestURL(r Repo, number int) string
	RepoURL(r Repo) string
	BranchURL(r Repo, branch string) string
	// IsChangeRequestURL re-validates a composed URL before the OS browser opens it.
	IsChangeRequestURL(ctx context.Context, u *url.URL) bool
	ParseLink(raw string) (Link, bool)
}

// ChangeRequestSync is optional: pages change requests by recency, probes cheaply for change and
// refreshes review and checks in batches; else per-branch lookups.
type ChangeRequestSync interface {
	// Page returns change requests, closed included, newest update first, after cursor.
	Page(ctx context.Context, r Repo, cursor string, first int) (ChangeRequestPage, Status)
	// Probe reports whether anything changed since etag; an unchanged probe costs no rate limit.
	Probe(ctx context.Context, r Repo, etag string) (changed bool, newETag string, s Status)
	// Checks returns the review and checks state of the nodeIDs; a missing id no longer exists or
	// is invisible.
	Checks(ctx context.Context, r Repo, nodeIDs []string) ([]ChangeRequest, Status)
}

// Review events.
const (
	ReviewApprove        = "approve"
	ReviewComment        = "comment"
	ReviewRequestChanges = "requestChanges"
)

// MaxHostCommentBytes bounds a comment body; GitHub caps one at 65,536 characters.
const MaxHostCommentBytes = 64 << 10

// Review is one submitted review; CommitSHA is the head it applies to.
type Review struct {
	Event     string
	Body      string // "" only for ReviewApprove
	CommitSHA string
}

type ReviewTarget struct {
	Title   string
	State   string
	HeadSha string
	Author  string // host login; "" if none
}

// ChangeRequestReviews is optional: a provider that reviews and comments on change requests.
type ChangeRequestReviews interface {
	ReviewTarget(ctx context.Context, r Repo, number int) (ReviewTarget, Status)
	SubmitReview(ctx context.Context, r Repo, number int, rv Review) Status
	Comment(ctx context.Context, r Repo, number int, body string) Status
}

// BranchLink is a pasted change-request or branch link: Number > 0 names a change request, else
// TreePath follows the branch.
type BranchLink struct {
	Repo     Repo
	Number   int
	TreePath string
	Issue    bool
}

type ChangeRequestHead struct {
	ChangeRequest
	Author string // host login; "" if deleted
}

// BranchLinks is optional: a provider that resolves a pasted link to a branch.
type BranchLinks interface {
	ParseBranchLink(ctx context.Context, raw string) (BranchLink, bool)
	ChangeRequestHead(ctx context.Context, r Repo, number int) (ChangeRequestHead, Status)
	// ChangeRequestRef is the ref the base repo serves a change request's head at.
	ChangeRequestRef(number int) string
}

// LinkDetail is what a provider knows of one issue or change request.
type LinkDetail struct {
	URL           string
	Title         string
	ChangeRequest bool
}

// LinkDetails is optional: a provider that reads an issue or change request's title and kind.
type LinkDetails interface {
	// LinkDetail reads number in r; the issue endpoint of a host that serves both kinds is enough.
	LinkDetail(ctx context.Context, r Repo, number int) (LinkDetail, Status)
}

// ChangeRequestLinks is optional: a provider that recognises a change request link.
type ChangeRequestLinks interface {
	// ParseChangeRequestLink reads repo and number from a change request link; tabs, query and
	// fragment are ignored.
	ParseChangeRequestLink(ctx context.Context, raw string) (Repo, int, bool)
}

type ChangeRequestPage struct {
	Items     []ChangeRequest
	EndCursor string
	HasNext   bool
	RateLimit RateLimit
}

// RateLimit is the host's remaining call budget; zero means unknown.
type RateLimit struct {
	Remaining int
	ResetAt   time.Time
}

// CLISetup is optional: a provider driven by a local CLI that Settings explains how to install.
type CLISetup interface {
	Setup() clisetup.Setup
	// CLIStatus probes the CLI against the primary account scope; refresh drops the cached probe.
	CLIStatus(ctx context.Context, refresh bool) Status
}
