// Package gitrpc is the test copy of the wire types of apps/kira-space/internal/gitrpc.
package gitrpc

import (
	"encoding/json"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/gitclient"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/githost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/gitreview"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/porcelain"
)

type AppInitResult struct {
	ServerVersion string              `json:"serverVersion"`
	Git           gitclient.GitStatus `json:"git"`
	DateFormat    string              `json:"dateFormat"`
}

type RepoOpenParams struct {
	Path string `json:"path"`
}

type RepoCloseParams struct {
	RepoID string `json:"repoId"`
}

type RepoOpenResult struct {
	Kind string                 `json:"kind"`
	Repo *gitclient.RepoSummary `json:"repo,omitempty"`
	Path string                 `json:"path,omitempty"`
	Git  *gitclient.GitStatus   `json:"git,omitempty"`
}

type CommitRangeParams struct {
	Base   string `json:"base"`
	Branch string `json:"branch"`
}

type SearchQueryParams struct {
	Text          string `json:"text"`
	CaseSensitive bool   `json:"caseSensitive"`
	WholeWord     bool   `json:"wholeWord"`
	Regex         bool   `json:"regex"`
}

type SearchRunParams struct {
	RepoID string            `json:"repoId"`
	Query  SearchQueryParams `json:"query"`
	Limit  *int              `json:"limit,omitempty"`
}

type SearchHit struct {
	SHA         string   `json:"sha"`
	Subject     string   `json:"subject"`
	AuthorName  string   `json:"authorName"`
	AuthorEmail string   `json:"authorEmail"`
	AuthorTime  int64    `json:"authorTime"`
	Fields      []string `json:"fields"`
}

type SearchRunResult struct {
	Kind      string      `json:"kind"`
	Hits      []SearchHit `json:"hits"`
	Total     int         `json:"total"`
	Truncated bool        `json:"truncated"`
	Scanned   int         `json:"scanned"`
	Complete  bool        `json:"complete"`
	Message   string      `json:"message,omitempty"`
}

type GraphStatusParams struct {
	RepoID string             `json:"repoId"`
	Range  *CommitRangeParams `json:"range,omitempty"`
}

type GraphStatusResult struct {
	Loaded    int  `json:"loaded"`
	Remaining int  `json:"remaining"`
	Exhausted bool `json:"exhausted"`
}

type GraphLoadMoreParams struct {
	RepoID string             `json:"repoId"`
	Pages  *int               `json:"pages,omitempty"`
	Range  *CommitRangeParams `json:"range,omitempty"`
}

type GraphLoadMoreResult struct {
	Started bool `json:"started"`
}

type GraphRefreshParams struct {
	RepoID string `json:"repoId"`
}

type GraphRefreshResult struct {
	Restarted bool `json:"restarted"`
}

type GraphReportFailureParams struct {
	RepoID string `json:"repoId"`
	Reason string `json:"reason"`
}

type GraphStreamParams struct {
	RepoID           string             `json:"repoId"`
	ResumeThroughRow *int               `json:"resumeThroughRow,omitempty"`
	Range            *CommitRangeParams `json:"range,omitempty"`
}

type CommitDetailParams struct {
	RepoID      string `json:"repoId"`
	SHA         string `json:"sha"`
	ParentIndex *int   `json:"parentIndex,omitempty"`
}

type CommitFileDiffParams struct {
	RepoID       string  `json:"repoId"`
	SHA          string  `json:"sha"`
	Path         string  `json:"path"`
	OriginalPath *string `json:"originalPath,omitempty"`
	ParentIndex  *int    `json:"parentIndex,omitempty"`
}

type FileReadParams struct {
	RepoID string `json:"repoId"`
	Rev    string `json:"rev"`
	Path   string `json:"path"`
}

type FileGoToTargetParams struct {
	RepoID string `json:"repoId"`
	Rev    string `json:"rev"`
	Path   string `json:"path"`
}

type BlameLineParams struct {
	RepoID string `json:"repoId"`
	Path   string `json:"path"`
	Line   int    `json:"line"`
	Rev    string `json:"rev,omitempty"`
}

type WorkingDetailParams struct {
	RepoID string `json:"repoId"`
}

type WorkingDetailResult struct {
	Files []porcelain.FileChange `json:"files"`
}

type GraphChunk struct {
	RepoID    string          `json:"repoId"`
	Seq       int             `json:"seq"`
	From      int             `json:"from"`
	To        int             `json:"to"`
	Source    string          `json:"source"`
	Remaining int             `json:"remaining"`
	Exhausted bool            `json:"exhausted"`
	Commits   json.RawMessage `json:"commits"`
}

type RefsListParams struct {
	RepoID string `json:"repoId"`
}

type StatusGetParams struct {
	RepoID string `json:"repoId"`
}

type PreflightCheckoutParams struct {
	RepoID string `json:"repoId"`
	Target string `json:"target"`
	Mode   string `json:"mode"`
}

type OpRunParams struct {
	RepoID string               `json:"repoId"`
	Op     gitsession.OpRequest `json:"op"`
}

type StashListParams struct {
	RepoID string `json:"repoId"`
}

type StashListResult struct {
	Entries []porcelain.StashEntry `json:"entries"`
}

type StashShowParams struct {
	RepoID string `json:"repoId"`
	SHA    string `json:"sha"`
}

type PreflightStashBranchParams struct {
	RepoID string `json:"repoId"`
	SHA    string `json:"sha"`
	Branch string `json:"branch"`
}

type ReviewResolveBaseParams struct {
	RepoID string  `json:"repoId"`
	Branch string  `json:"branch"`
	Base   *string `json:"base,omitempty"`
}

type RemotePullPreflightParams struct {
	RepoID string `json:"repoId"`
	Branch string `json:"branch"`
}

type RemotePushPreflightParams struct {
	RepoID string `json:"repoId"`
	Branch string `json:"branch"`
	Remote string `json:"remote"`
}

type RemoteRunParams struct {
	RepoID string `json:"repoId"`
	gitsession.RemoteOpParams
}

type RemoteCancelParams struct {
	RepoID string `json:"repoId"`
}

type RemoteCancelResult struct {
	Cancelled bool `json:"cancelled"`
}

type ReviewFilesParams struct {
	RepoID string `json:"repoId"`
	Branch string `json:"branch"`
	Base   string `json:"base"`
}

type ReviewRemovedListParams struct {
	RepoID string `json:"repoId"`
	Branch string `json:"branch"`
	Base   string `json:"base"`
}

type ReviewRemovedDismissParams struct {
	RepoID string   `json:"repoId"`
	Branch string   `json:"branch"`
	IDs    []string `json:"ids"`
}

type ReviewRemovedDismissResult struct {
	Dismissed int `json:"dismissed"`
}

type ReviewFileDiffParams struct {
	RepoID string `json:"repoId"`
	Branch string `json:"branch"`
	Base   string `json:"base"`
	Path   string `json:"path"`
	Mode   string `json:"mode"`
}

type ReviewMarkParams struct {
	RepoID   string                `json:"repoId"`
	Branch   string                `json:"branch"`
	Path     string                `json:"path"`
	Reviewed bool                  `json:"reviewed"`
	Ranges   []gitreview.LineRange `json:"ranges,omitempty" genwire:"nullable"`
}

type ReviewMarkResult struct {
	Review gitsession.ReviewFileStatus `json:"review"`
}

type ReviewMarkManyParams struct {
	RepoID   string   `json:"repoId"`
	Branch   string   `json:"branch"`
	Paths    []string `json:"paths"`
	Reviewed bool     `json:"reviewed"`
}

type ReviewMarkManyEntry struct {
	Path   string                      `json:"path"`
	Review gitsession.ReviewFileStatus `json:"review"`
}

type ReviewMarkManyResult struct {
	Results []ReviewMarkManyEntry `json:"results"`
}

type ReviewSnapshotParams struct {
	RepoID string `json:"repoId"`
	Branch string `json:"branch"`
	Path   string `json:"path"`
}

type ReviewCommentAddParams struct {
	RepoID string              `json:"repoId"`
	Branch string              `json:"branch"`
	Path   string              `json:"path"`
	At     string              `json:"at"`
	Range  gitreview.LineRange `json:"range"`
	Body   string              `json:"body"`
	Kind   string              `json:"kind,omitempty"`
}

type ReviewCommentSetStateParams struct {
	RepoID string `json:"repoId"`
	Branch string `json:"branch"`
	ID     string `json:"id"`
	State  string `json:"state"`
}

type ReviewCommentSetStateResult struct {
	Changed bool `json:"changed"`
}

type ReviewCommentReplyParams struct {
	RepoID string `json:"repoId"`
	Branch string `json:"branch"`
	ID     string `json:"id"`
	Body   string `json:"body"`
}

type ReviewCommentReplyResult struct {
	Comment gitsession.CommentEntry `json:"comment"`
}

type ReviewCommentEditParams struct {
	RepoID string `json:"repoId"`
	Branch string `json:"branch"`
	ID     string `json:"id"`
	Body   string `json:"body"`
	Kind   string `json:"kind"`
}

type ReviewCommentEditResult struct {
	Changed bool `json:"changed"`
}

type ReviewCommentAddResult struct {
	Comment gitsession.CommentEntry `json:"comment"`
}

type ReviewCommentListParams struct {
	RepoID string `json:"repoId"`
	Branch string `json:"branch"`
	At     string `json:"at,omitempty"`
}

type ReviewCommentRemoveParams struct {
	RepoID string `json:"repoId"`
	Branch string `json:"branch"`
	ID     string `json:"id"`
}

type ReviewCommentRemoveResult struct {
	Removed bool `json:"removed"`
}

type ReviewCommentClearParams struct {
	RepoID string `json:"repoId"`
	Branch string `json:"branch"`
}

type ReviewCommentClearResult struct {
	Removed int `json:"removed"`
}

type ReviewCommentExportParams struct {
	RepoID string `json:"repoId"`
	Branch string `json:"branch"`
	At     string `json:"at,omitempty"`
}

type ReviewCommentExportResult struct {
	At   string `json:"at"`
	Text string `json:"text"`
}

type RepoSettingsSnapshot struct {
	GraphPageSize         int      `json:"kiraSpace.graph.pageSize"`
	GraphScope            string   `json:"kiraSpace.graph.scope"`
	StashShowInGraph      bool     `json:"kiraSpace.stash.showInGraph"`
	StashIncludeUntracked bool     `json:"kiraSpace.stash.includeUntracked"`
	ReviewBaseCandidates  []string `json:"kiraSpace.review.baseCandidates"`
	PullStrategy          string   `json:"kiraSpace.pull.strategy"`
	GitHostProvider       string   `json:"kiraSpace.gitHost.provider"`
	WorktreePrepareScript string   `json:"kiraSpace.worktree.prepareScript"`
	WorktreeBasePath      string   `json:"kiraSpace.worktree.basePath"`
	CheckoutAutoStash     bool     `json:"kiraSpace.checkout.autoStash"`
}

type RepoSettingsGetParams struct {
	RepoID string `json:"repoId"`
}

type RepoSettingsPatchWire struct {
	GraphPageSize         *int      `json:"kiraSpace.graph.pageSize,omitempty"`
	GraphScope            *string   `json:"kiraSpace.graph.scope,omitempty"`
	StashShowInGraph      *bool     `json:"kiraSpace.stash.showInGraph,omitempty"`
	StashIncludeUntracked *bool     `json:"kiraSpace.stash.includeUntracked,omitempty"`
	ReviewBaseCandidates  *[]string `json:"kiraSpace.review.baseCandidates,omitempty"`
	PullStrategy          *string   `json:"kiraSpace.pull.strategy,omitempty"`
	GitHostProvider       *string   `json:"kiraSpace.gitHost.provider,omitempty"`
	WorktreePrepareScript *string   `json:"kiraSpace.worktree.prepareScript,omitempty"`
	WorktreeBasePath      *string   `json:"kiraSpace.worktree.basePath,omitempty"`
	CheckoutAutoStash     *bool     `json:"kiraSpace.checkout.autoStash,omitempty"`
}

type RepoSettingsSetParams struct {
	RepoID string                `json:"repoId"`
	Patch  RepoSettingsPatchWire `json:"patch"`
}

type RepoSettingsChangedPayload struct {
	RepoID   string               `json:"repoId"`
	Settings RepoSettingsSnapshot `json:"settings"`
}

type HostStatus struct {
	Kind    string `json:"kind"`
	Path    string `json:"path,omitempty"`
	Version string `json:"version,omitempty"`
	Host    string `json:"host,omitempty"`
	Account string `json:"account,omitempty"`
	Reason  string `json:"reason,omitempty"`
}

type ChangeRequestRecord struct {
	Number         int    `json:"number"`
	Title          string `json:"title"`
	URL            string `json:"url"`
	State          string `json:"state"`
	HeadRef        string `json:"headRef"`
	HeadSha        string `json:"headSha"`
	BaseRef        string `json:"baseRef"`
	UpdatedAt      int64  `json:"updatedAt"`
	Draft          bool   `json:"draft,omitempty"`
	ReviewDecision string `json:"reviewDecision,omitempty"`
	ChecksState    string `json:"checksState,omitempty"`
}

type ChangeRequestLookup struct {
	Kind           string                `json:"kind"`
	ChangeRequests []ChangeRequestRecord `json:"changeRequests,omitempty"`
	Status         *HostStatus           `json:"status,omitempty"`
}

type CommitResolveChangeRequestsParams struct {
	RepoID string `json:"repoId"`
	SHA    string `json:"sha"`
}

type BranchResolveChangeRequestParams struct {
	RepoID string `json:"repoId"`
	Branch string `json:"branch"`
}

type BranchChangeRequestIndexParams struct {
	RepoID string `json:"repoId"`
}

type BranchChangeRequest struct {
	Name          string              `json:"name"`
	ChangeRequest ChangeRequestRecord `json:"changeRequest"`
}

type BranchChangeRequestIndexResult struct {
	Complete bool                  `json:"complete"`
	SyncedAt int64                 `json:"syncedAt"`
	Branches []BranchChangeRequest `json:"branches"`
}

type BranchSyncChangeRequestsParams struct {
	RepoID  string `json:"repoId"`
	Focused *bool  `json:"focused,omitempty"`
	Wait    bool   `json:"wait,omitempty"`
}

type ChangeRequestBrowserUrlParams struct {
	RepoID string `json:"repoId"`
	Number int    `json:"number"`
}

type ChangeRequestBrowserUrlResult struct {
	URL *string `json:"url"`
}

type GitHostInfoParams struct {
	RepoID string `json:"repoId"`
}

type GitHostInfoResult struct {
	Host *githost.Info `json:"host"`
}

type ChangeRequestReview struct {
	Host         githost.Info `json:"host"`
	Number       int          `json:"number"`
	Title        string       `json:"title"`
	State        string       `json:"state"`
	HeadSha      string       `json:"headSha"`
	LocalHeadSha string       `json:"localHeadSha"`
	Author       string       `json:"author"`
	Viewer       string       `json:"viewer"`
	Own          bool         `json:"own"`
}

type ChangeRequestReviewStateResult struct {
	Kind   string      `json:"kind"`
	Status *HostStatus `json:"status,omitempty"`
	*ChangeRequestReview
}

type ChangeRequestReviewStateParams struct {
	RepoID string `json:"repoId"`
	Branch string `json:"branch"`
	Number int    `json:"number,omitempty"`
}

type ChangeRequestSubmitReviewParams struct {
	RepoID  string `json:"repoId"`
	Number  int    `json:"number"`
	Event   string `json:"event"`
	Body    string `json:"body"`
	HeadSha string `json:"headSha"`
}

type ChangeRequestCommentParams struct {
	RepoID string `json:"repoId"`
	Number int    `json:"number"`
	Body   string `json:"body"`
}

type ChangeRequestLineCommentParams struct {
	RepoID  string              `json:"repoId"`
	Number  int                 `json:"number"`
	Path    string              `json:"path"`
	Range   gitreview.LineRange `json:"range"`
	HeadSha string              `json:"headSha"`
	Body    string              `json:"body"`
}

type ChangeRequestLineCommentResult struct {
	Kind    string      `json:"kind"`
	Status  *HostStatus `json:"status,omitempty"`
	HeadSha string      `json:"headSha,omitempty"`
}

type ChangeRequestPostResult struct {
	Kind   string      `json:"kind"`
	Status *HostStatus `json:"status,omitempty"`
}

type WorktreeListParams struct {
	RepoID string `json:"repoId"`
}

type WorktreeListResult struct {
	Worktrees []gitsession.WorktreeEntry `json:"worktrees"`
}

type PreflightWorktreeAddParams struct {
	RepoID     string `json:"repoId"`
	Path       string `json:"path"`
	Mode       string `json:"mode"`
	Branch     string `json:"branch,omitempty"`
	StartPoint string `json:"startPoint,omitempty"`
}

type PreflightWorktreeRemoveParams struct {
	RepoID string `json:"repoId"`
	Path   string `json:"path"`
}

type ReviewSnapshotResult = gitsession.ReviewSnapshotResult

const ChunkRows = 500
const DefaultSearchLimit = 200
const MaxSearchLimit = 2000
const MaxResultBytes = 6291456
