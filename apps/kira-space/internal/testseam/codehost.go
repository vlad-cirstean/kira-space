package testseam

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/clisetup"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/githost"
	"github.com/kirathecat/kira-studio/internal/sidecar/hostcall"
)

// Host calls of a code host of codeHosts.extra: one per method of githost.Provider and of the
// optional interfaces the fake forge has. Each names the provider id, so ID() itself is no call.
const (
	CodeHostTerms                  = "test.codeHost.terms"
	CodeHostParseRemote            = "test.codeHost.parseRemote"
	CodeHostClaims                 = "test.codeHost.claims"
	CodeHostStatus                 = "test.codeHost.status"
	CodeHostAccount                = "test.codeHost.account"
	CodeHostForCommit              = "test.codeHost.forCommit"
	CodeHostForBranch              = "test.codeHost.forBranch"
	CodeHostOpen                   = "test.codeHost.open"
	CodeHostChangeRequestURL       = "test.codeHost.changeRequestURL"
	CodeHostRepoURL                = "test.codeHost.repoURL"
	CodeHostBranchURL              = "test.codeHost.branchURL"
	CodeHostIsChangeRequestURL     = "test.codeHost.isChangeRequestURL"
	CodeHostParseLink              = "test.codeHost.parseLink"
	CodeHostPage                   = "test.codeHost.page"
	CodeHostProbe                  = "test.codeHost.probe"
	CodeHostChecks                 = "test.codeHost.checks"
	CodeHostReviewTarget           = "test.codeHost.reviewTarget"
	CodeHostSubmitReview           = "test.codeHost.submitReview"
	CodeHostComment                = "test.codeHost.comment"
	CodeHostParseChangeRequestLink = "test.codeHost.parseChangeRequestLink"
	CodeHostCommentOnLines         = "test.codeHost.commentOnLines"
	CodeHostSetup                  = "test.codeHost.setup"
	CodeHostCLIStatus              = "test.codeHost.cliStatus"
)

type CodeHostRef struct {
	Provider string `json:"provider"`
}

// CodeHostTextArgs carries the one string a method takes: a remote URL, a host, or a link.
type CodeHostTextArgs struct {
	Provider string `json:"provider"`
	Text     string `json:"text"`
}

type CodeHostRepoArgs struct {
	Provider string       `json:"provider"`
	Repo     githost.Repo `json:"repo"`
}

type CodeHostCommitArgs struct {
	Provider string       `json:"provider"`
	Repo     githost.Repo `json:"repo"`
	SHA      string       `json:"sha"`
}

type CodeHostBranchArgs struct {
	Provider string       `json:"provider"`
	Repo     githost.Repo `json:"repo"`
	Branch   string       `json:"branch"`
}

type CodeHostNumberArgs struct {
	Provider string       `json:"provider"`
	Repo     githost.Repo `json:"repo"`
	Number   int          `json:"number"`
}

type CodeHostPageArgs struct {
	Provider string       `json:"provider"`
	Repo     githost.Repo `json:"repo"`
	Cursor   string       `json:"cursor"`
	First    int          `json:"first"`
}

type CodeHostProbeArgs struct {
	Provider string       `json:"provider"`
	Repo     githost.Repo `json:"repo"`
	ETag     string       `json:"etag"`
}

type CodeHostChecksArgs struct {
	Provider string       `json:"provider"`
	Repo     githost.Repo `json:"repo"`
	NodeIDs  []string     `json:"nodeIds"`
}

type CodeHostReviewArgs struct {
	Provider string         `json:"provider"`
	Repo     githost.Repo   `json:"repo"`
	Number   int            `json:"number"`
	Review   githost.Review `json:"review"`
}

type CodeHostCommentArgs struct {
	Provider string       `json:"provider"`
	Repo     githost.Repo `json:"repo"`
	Number   int          `json:"number"`
	Body     string       `json:"body"`
}

type CodeHostLineCommentArgs struct {
	Provider string              `json:"provider"`
	Repo     githost.Repo        `json:"repo"`
	Number   int                 `json:"number"`
	Comment  githost.LineComment `json:"comment"`
}

type CodeHostCLIStatusArgs struct {
	Provider string `json:"provider"`
	Refresh  bool   `json:"refresh"`
}

// HostStatus is githost.Status with the fields its own JSON leaves out.
type HostStatus struct {
	Kind        string   `json:"kind"`
	Path        string   `json:"path"`
	Version     string   `json:"version"`
	Host        string   `json:"host"`
	Account     string   `json:"account"`
	Site        string   `json:"site"`
	Probed      []string `json:"probed"`
	Reason      string   `json:"reason"`
	RateLimited bool     `json:"rateLimited"`
	// ResetAtMs 0 is unknown.
	ResetAtMs int64 `json:"resetAtMs"`
	Gone      bool  `json:"gone"`
}

type CodeHostRemoteResult struct {
	Repo githost.Repo `json:"repo"`
	OK   bool         `json:"ok"`
}

type CodeHostBoolResult struct {
	OK bool `json:"ok"`
}

type CodeHostAccountResult struct {
	Account string `json:"account"`
}

type CodeHostListResult struct {
	Items  []githost.ChangeRequest `json:"items"`
	Status HostStatus              `json:"status"`
}

type CodeHostURLResult struct {
	URL string `json:"url"`
}

type CodeHostLinkResult struct {
	Link githost.Link `json:"link"`
	OK   bool         `json:"ok"`
}

type CodeHostPageResult struct {
	Page   githost.ChangeRequestPage `json:"page"`
	Status HostStatus                `json:"status"`
}

type CodeHostProbeResult struct {
	Changed bool       `json:"changed"`
	ETag    string     `json:"etag"`
	Status  HostStatus `json:"status"`
}

type CodeHostReviewTargetResult struct {
	Target githost.ReviewTarget `json:"target"`
	Status HostStatus           `json:"status"`
}

type CodeHostChangeRequestLinkResult struct {
	Repo   githost.Repo `json:"repo"`
	Number int          `json:"number"`
	OK     bool         `json:"ok"`
}

var codeHostCalls = []hostcall.Method{
	{Name: CodeHostTerms, Args: CodeHostRef{}, Result: githost.Terms{}},
	{Name: CodeHostParseRemote, Args: CodeHostTextArgs{}, Result: CodeHostRemoteResult{}},
	{Name: CodeHostClaims, Args: CodeHostTextArgs{}, Result: CodeHostBoolResult{}},
	{Name: CodeHostStatus, Args: CodeHostRepoArgs{}, Result: HostStatus{}},
	{Name: CodeHostAccount, Args: CodeHostRepoArgs{}, Result: CodeHostAccountResult{}},
	{Name: CodeHostForCommit, Args: CodeHostCommitArgs{}, Result: CodeHostListResult{}},
	{Name: CodeHostForBranch, Args: CodeHostBranchArgs{}, Result: CodeHostListResult{}},
	{Name: CodeHostOpen, Args: CodeHostRepoArgs{}, Result: CodeHostListResult{}},
	{Name: CodeHostChangeRequestURL, Args: CodeHostNumberArgs{}, Result: CodeHostURLResult{}},
	{Name: CodeHostRepoURL, Args: CodeHostRepoArgs{}, Result: CodeHostURLResult{}},
	{Name: CodeHostBranchURL, Args: CodeHostBranchArgs{}, Result: CodeHostURLResult{}},
	{Name: CodeHostIsChangeRequestURL, Args: CodeHostTextArgs{}, Result: CodeHostBoolResult{}},
	{Name: CodeHostParseLink, Args: CodeHostTextArgs{}, Result: CodeHostLinkResult{}},
	{Name: CodeHostPage, Args: CodeHostPageArgs{}, Result: CodeHostPageResult{}},
	{Name: CodeHostProbe, Args: CodeHostProbeArgs{}, Result: CodeHostProbeResult{}},
	{Name: CodeHostChecks, Args: CodeHostChecksArgs{}, Result: CodeHostListResult{}},
	{Name: CodeHostReviewTarget, Args: CodeHostNumberArgs{}, Result: CodeHostReviewTargetResult{}},
	{Name: CodeHostSubmitReview, Args: CodeHostReviewArgs{}, Result: HostStatus{}},
	{Name: CodeHostComment, Args: CodeHostCommentArgs{}, Result: HostStatus{}},
	{Name: CodeHostParseChangeRequestLink, Args: CodeHostTextArgs{}, Result: CodeHostChangeRequestLinkResult{}},
	{Name: CodeHostCommentOnLines, Args: CodeHostLineCommentArgs{}, Result: HostStatus{}},
	{Name: CodeHostSetup, Args: CodeHostRef{}, Result: clisetup.Setup{}},
	{Name: CodeHostCLIStatus, Args: CodeHostCLIStatusArgs{}, Result: HostStatus{}},
}
