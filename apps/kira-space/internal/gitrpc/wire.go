package gitrpc

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/githost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitreview"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
)

// AppInitResult is the server contract's app.init: the webview contract's AppInitResult minus host/capabilities/settings, which belong to the editor, not Kira Space.
type AppInitResult struct {
	ServerVersion string              `json:"serverVersion"`
	Git           gitclient.GitStatus `json:"git"`
	// DateFormat is Kira Space's app-wide appearance.dateFormat ("relative" | "absolute").
	DateFormat string `json:"dateFormat"`
}

// RepoOpenParams is repo.open's request — @kira/git-ipc's shape (a bare path).
type RepoOpenParams struct {
	Path string `json:"path"`
}

// RepoCloseParams is repo.close's request.
type RepoCloseParams struct {
	RepoID string `json:"repoId"`
}

// RepoOpenResult is repo.open's result — structurally matches @kira/git-ipc's RepoOpenResult
// union. JSON tags unchanged.
type RepoOpenResult struct {
	Kind string                 `json:"kind"` // "ok" | "notARepository" | "gitUnavailable"
	Repo *gitclient.RepoSummary `json:"repo,omitempty"`
	Path string                 `json:"path,omitempty"`
	Git  *gitclient.GitStatus   `json:"git,omitempty"`
}

// CommitRangeParams is @kira/git-ipc's CommitRange, the <base>..<branch> a graph.* call's `range` selects: the same WalkSpec.Range every scoped walk carries, not a second shape.
type CommitRangeParams struct {
	Base   string `json:"base"`
	Branch string `json:"branch"`
}

// search.run: commits-only (no `scope`; refs/both are resolved client-side).

// SearchQueryParams is search.run's query shape — @kira/git-ipc's SearchQueryParams verbatim.
type SearchQueryParams struct {
	Text          string `json:"text"`
	CaseSensitive bool   `json:"caseSensitive"`
	WholeWord     bool   `json:"wholeWord"`
	Regex         bool   `json:"regex"`
}

// SearchRunParams is search.run's request.
type SearchRunParams struct {
	RepoID string            `json:"repoId"`
	Query  SearchQueryParams `json:"query"`
	Limit  *int              `json:"limit,omitempty"`
}

// SearchHit is one matched commit — @kira/git-ipc's CommitSearchHit.
type SearchHit struct {
	SHA         string   `json:"sha"`
	Subject     string   `json:"subject"`
	AuthorName  string   `json:"authorName"`
	AuthorEmail string   `json:"authorEmail"`
	AuthorTime  int64    `json:"authorTime"`
	Fields      []string `json:"fields"`
}

// SearchRunResult is search.run's result: @kira/git-ipc's two-member SearchRunResult union flattened onto one struct (Kind selects the
// meaningful fields), "ok" | "invalidPattern".
type SearchRunResult struct {
	Kind string `json:"kind"`

	// "ok"
	Hits      []SearchHit `json:"hits"`
	Total     int         `json:"total"`
	Truncated bool        `json:"truncated"`
	Scanned   int         `json:"scanned"`
	Complete  bool        `json:"complete"`

	// "invalidPattern"
	Message string `json:"message,omitempty"`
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

// commitsBlob marshals as {"$fb":"gitwire/1","d":{"$blob":true}}, the marker naming where the frame's out-of-band FlatBuffer goes once the graph plane substitutes it;
// the plane never learns what a chunk is.
type commitsBlob struct{}

func (commitsBlob) MarshalJSON() ([]byte, error) {
	return []byte(`{"$fb":"gitwire/1","d":{"$blob":true}}`), nil
}

// MaxResultBytes caps commit.fileDiff/file.read's encoded result: under the bound-call result size, far above what a 1 MiB patch
// (gitsession.MaxPatchBytes) produces (~2.5 MiB worst realistic case).
const MaxResultBytes = 6 << 20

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

// FileReadParams is file.read's request, a server-only method called by the extension's virtual-document source, never the webview.
type FileReadParams struct {
	RepoID string `json:"repoId"`
	Rev    string `json:"rev"`
	Path   string `json:"path"`
}

// FileGoToTargetParams is file.goToTarget's request, server-only: the extension maps the returned hunks across the drift itself via @kira/git-core's mapLineAcrossDiff.
type FileGoToTargetParams struct {
	RepoID string `json:"repoId"`
	Rev    string `json:"rev"`
	Path   string `json:"path"`
}

// BlameLineParams is blame.line's request. line is 1-based. An empty Rev blames the
// working tree; a Rev blames that revision's blob, so Path may no longer exist on disk.
type BlameLineParams struct {
	RepoID string `json:"repoId"`
	Path   string `json:"path"`
	Line   int    `json:"line"`
	Rev    string `json:"rev,omitempty"`
}

// WorkingDetailParams is working.detail's request, the uncommitted-changes strip's click-through: commit.detail's params minus the sha.
type WorkingDetailParams struct {
	RepoID string `json:"repoId"`
}

// WorkingDetailResult wraps the contract's bare `readonly FileChange[]` in one field: a JSON-RPC result is always an object
// (as commit.fileDiff's result wraps its FileDiffBody).
type WorkingDetailResult struct {
	Files []porcelain.FileChange `json:"files"`
}

// graphChunk is graph.stream's chunk envelope, @kira/git-ipc's StreamChunkOf<'graph.stream'> field for field with `commits` replaced by the marker above.
type graphChunk struct {
	RepoID    string      `json:"repoId"`
	Seq       int         `json:"seq"`
	From      int         `json:"from"`
	To        int         `json:"to"`
	Source    string      `json:"source"` // "git" | "cache"
	Remaining int         `json:"remaining"`
	Exhausted bool        `json:"exhausted"`
	Commits   commitsBlob `json:"commits"`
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
	Mode   string `json:"mode"` // "switch" | "detach"
}

// OpRunParams is op.run's request; Op is gitsession's flattened decode of the wire's nineteen-member OpRequest union.
type OpRunParams struct {
	RepoID string               `json:"repoId"`
	Op     gitsession.OpRequest `json:"op"`
}

type StashListParams struct {
	RepoID string `json:"repoId"`
}

// StashListResult mirrors @kira/git-ipc's `stash.list` result — `{entries: StashEntry[]}`.
type StashListResult struct {
	Entries []porcelain.StashEntry `json:"entries"`
}

// StashShowParams is stash.show's request.
type StashShowParams struct {
	RepoID string `json:"repoId"`
	SHA    string `json:"sha"`
}

// PreflightStashBranchParams is preflight.stashBranch's request.
type PreflightStashBranchParams struct {
	RepoID string `json:"repoId"`
	SHA    string `json:"sha"`
	Branch string `json:"branch"`
}

// review.resolveBase's result is gitreview.BaseResolution: gitrpc keeps no second copy of a shape gitreview already produces JSON-tagged.

// ReviewResolveBaseParams is review.resolveBase's request.
type ReviewResolveBaseParams struct {
	RepoID string  `json:"repoId"`
	Branch string  `json:"branch"`
	Base   *string `json:"base,omitempty"`
}

// remote.pullPreflight/pushPreflight results are gitpreflight's PullPreflight/PushPreflight: no gitrpc-owned copy of a shape that package already JSON-tags.

// RemotePullPreflightParams is remote.pullPreflight's request.
type RemotePullPreflightParams struct {
	RepoID string `json:"repoId"`
	Branch string `json:"branch"`
}

// RemotePushPreflightParams is remote.pushPreflight's request.
type RemotePushPreflightParams struct {
	RepoID string `json:"repoId"`
	Branch string `json:"branch"`
	Remote string `json:"remote"`
}

// RemoteRunParams is remote.run's request: RepoID plus gitsession's flattened operation fields, embedded so JSON decode flattens them
// (the wire params are flat, unlike op.run's `op` key).
type RemoteRunParams struct {
	RepoID string `json:"repoId"`
	gitsession.RemoteOpParams
}

// RemoteCancelParams is remote.cancel's request.
type RemoteCancelParams struct {
	RepoID string `json:"repoId"`
}

// RemoteCancelResult mirrors remote.cancel's `{cancelled: boolean}`, never an error: a cancel racing a finished, never-running or non-killable op is ordinary.
type RemoteCancelResult struct {
	Cancelled bool `json:"cancelled"`
}

// ReviewFilesParams is review.files' request: base is needed for the range's merge-base, but the session is keyed on (repoId, branch) alone.
type ReviewFilesParams struct {
	RepoID string `json:"repoId"`
	Branch string `json:"branch"`
	Base   string `json:"base"`
}

// ReviewRemovedListParams is review.removed.list's request.
type ReviewRemovedListParams struct {
	RepoID string `json:"repoId"`
	Branch string `json:"branch"`
	Base   string `json:"base"`
}

// ReviewRemovedDismissParams is review.removed.dismiss's request.
type ReviewRemovedDismissParams struct {
	RepoID string   `json:"repoId"`
	Branch string   `json:"branch"`
	IDs    []string `json:"ids"`
}

// ReviewRemovedDismissResult carries the number of entries dismissed.
type ReviewRemovedDismissResult struct {
	Dismissed int `json:"dismissed"`
}

// ReviewFileDiffParams is review.fileDiff's request.
type ReviewFileDiffParams struct {
	RepoID string `json:"repoId"`
	Branch string `json:"branch"`
	Base   string `json:"base"`
	Path   string `json:"path"`
	Mode   string `json:"mode"` // "range" | "sinceReview"
}

// ReviewMarkParams is review.mark's request, with no base (a write is a fact about repo, branch, path). Omitted Ranges (not merely empty) means the whole file.
type ReviewMarkParams struct {
	RepoID   string                `json:"repoId"`
	Branch   string                `json:"branch"`
	Path     string                `json:"path"`
	Reviewed bool                  `json:"reviewed"`
	Ranges   []gitreview.LineRange `json:"ranges,omitempty"`
}

// ReviewMarkResult is review.mark's result — the resulting status, so the file list updates
// from the response rather than re-requesting review.files after every checkbox.
type ReviewMarkResult struct {
	Review gitsession.ReviewFileStatus `json:"review"`
}

// ReviewMarkManyParams is review.markMany's request: whole-file marks for several paths.
type ReviewMarkManyParams struct {
	RepoID   string   `json:"repoId"`
	Branch   string   `json:"branch"`
	Paths    []string `json:"paths"`
	Reviewed bool     `json:"reviewed"`
}

// ReviewMarkManyEntry is one path's resulting status.
type ReviewMarkManyEntry struct {
	Path   string                      `json:"path"`
	Review gitsession.ReviewFileStatus `json:"review"`
}

// ReviewMarkManyResult is review.markMany's result, one entry per distinct path.
type ReviewMarkManyResult struct {
	Results []ReviewMarkManyEntry `json:"results"`
}

// ReviewSnapshotParams is review.snapshot's request.
type ReviewSnapshotParams struct {
	RepoID string `json:"repoId"`
	Branch string `json:"branch"`
	Path   string `json:"path"`
}

// ReviewSnapshotResult is review.snapshot's result: gitsession's wire-shaped type (Kind is
// "none" | "text" | "binary" | "tooLarge" | "absent"; Text is set only for "text").
type ReviewSnapshotResult = gitsession.ReviewSnapshotResult

// review.comment.list's result is gitsession.CommentListResult.

// ReviewCommentAddParams is review.comment.add's request. `at` is required, with no default: it
// is the revision the caller says it was reading, and there is no safe guess for it.
type ReviewCommentAddParams struct {
	RepoID string              `json:"repoId"`
	Branch string              `json:"branch"`
	Path   string              `json:"path"`
	At     string              `json:"at"`
	Range  gitreview.LineRange `json:"range"`
	Body   string              `json:"body"`
	Kind   string              `json:"kind,omitempty"` // change (default) | question
}

// ReviewCommentSetStateParams is review.comment.setState's request.
type ReviewCommentSetStateParams struct {
	RepoID string `json:"repoId"`
	Branch string `json:"branch"`
	ID     string `json:"id"`
	State  string `json:"state"` // open | addressed
}

// ReviewCommentSetStateResult is false when the id matches nothing.
type ReviewCommentSetStateResult struct {
	Changed bool `json:"changed"`
}

// ReviewCommentEditParams is review.comment.edit's request.
type ReviewCommentEditParams struct {
	RepoID string `json:"repoId"`
	Branch string `json:"branch"`
	ID     string `json:"id"`
	Body   string `json:"body"`
	Kind   string `json:"kind"` // change | question
}

// ReviewCommentEditResult is false when the id matches nothing.
type ReviewCommentEditResult struct {
	Changed bool `json:"changed"`
}

// ReviewCommentAddResult carries the whole new comment, id included, so the extension can render
// its thread from the response instead of re-listing.
type ReviewCommentAddResult struct {
	Comment gitsession.CommentEntry `json:"comment"`
}

// ReviewCommentListParams is review.comment.list's request — `at` optional, defaulting to the
// branch tip.
type ReviewCommentListParams struct {
	RepoID string `json:"repoId"`
	Branch string `json:"branch"`
	At     string `json:"at,omitempty"`
}

// ReviewCommentRemoveParams is review.comment.remove's request.
type ReviewCommentRemoveParams struct {
	RepoID string `json:"repoId"`
	Branch string `json:"branch"`
	ID     string `json:"id"`
}

// ReviewCommentRemoveResult is `false`, not an error, for a row already gone — two windows
// sharing one session is the designed state, not a client mistake.
type ReviewCommentRemoveResult struct {
	Removed bool `json:"removed"`
}

// ReviewCommentClearParams is review.comment.clear's request.
type ReviewCommentClearParams struct {
	RepoID string `json:"repoId"`
	Branch string `json:"branch"`
}

// ReviewCommentClearResult carries the removed count so the pane can announce it.
type ReviewCommentClearResult struct {
	Removed int `json:"removed"`
}

// ReviewCommentExportParams is review.comment.export's request — `at` optional, same default
// as list.
type ReviewCommentExportParams struct {
	RepoID string `json:"repoId"`
	Branch string `json:"branch"`
	At     string `json:"at,omitempty"`
}

// ReviewCommentExportResult's Text is "" for a session with no comments — never a header-only
// placeholder.
type ReviewCommentExportResult struct {
	At   string `json:"at"`
	Text string `json:"text"`
}

// RepoSettingsSnapshot is repoSettings.get/set's result: settings in their per-repo table, every leaf scoped by repoId.
type RepoSettingsSnapshot struct {
	GraphPageSize         int      `json:"kiraSpace.graph.pageSize"`
	GraphScope            string   `json:"kiraSpace.graph.scope"`
	StashShowInGraph      bool     `json:"kiraSpace.stash.showInGraph"`
	StashIncludeUntracked bool     `json:"kiraSpace.stash.includeUntracked"`
	ReviewBaseCandidates  []string `json:"kiraSpace.review.baseCandidates"`
	PullStrategy          string   `json:"kiraSpace.pull.strategy"`
	// GitHostProvider is "auto", "off" or a provider id; default "auto".
	GitHostProvider string `json:"kiraSpace.gitHost.provider"`
	// WorktreePrepareScript and WorktreeBasePath are the per-repo worktree creation settings.
	WorktreePrepareScript string `json:"kiraSpace.worktree.prepareScript"`
	WorktreeBasePath      string `json:"kiraSpace.worktree.basePath"`
	// CheckoutAutoStash is read CLIENT-SIDE ONLY (the server never consults it: the fail-safe direction) to decide whether a blocked
	// checkout is re-issued with autoStash:true or falls through to the old CheckoutDialog.
	CheckoutAutoStash bool `json:"kiraSpace.checkout.autoStash"`
}

// RepoSettingsGetParams is repoSettings.get's request.
type RepoSettingsGetParams struct {
	RepoID string `json:"repoId"`
}

// RepoSettingsPatchWire mirrors RepoSettingsSnapshot's `.partial()` shape: every leaf optional, present only when the caller changes it.
type RepoSettingsPatchWire struct {
	GraphPageSize         *int      `json:"kiraSpace.graph.pageSize,omitempty"`
	GraphScope            *string   `json:"kiraSpace.graph.scope,omitempty"`
	StashShowInGraph      *bool     `json:"kiraSpace.stash.showInGraph,omitempty"`
	StashIncludeUntracked *bool     `json:"kiraSpace.stash.includeUntracked,omitempty"`
	ReviewBaseCandidates  *[]string `json:"kiraSpace.review.baseCandidates,omitempty"`
	PullStrategy          *string   `json:"kiraSpace.pull.strategy,omitempty"`
	GitHostProvider       *string   `json:"kiraSpace.gitHost.provider,omitempty"`
	// WorktreePrepareScript is decoded only so repoSettings.set can refuse it (json.Unmarshal drops
	// unknown keys silently, which would report success). Never written from the wire.
	WorktreePrepareScript *string `json:"kiraSpace.worktree.prepareScript,omitempty"`
	WorktreeBasePath      *string `json:"kiraSpace.worktree.basePath,omitempty"`
	CheckoutAutoStash     *bool   `json:"kiraSpace.checkout.autoStash,omitempty"`
}

// RepoSettingsSetParams is repoSettings.set's request.
type RepoSettingsSetParams struct {
	RepoID string                `json:"repoId"`
	Patch  RepoSettingsPatchWire `json:"patch"`
}

// RepoSettingsChangedPayload is repoSettings.changed's payload, emitted to every connected client (via internal/notify.Emitter[T]) whichever key changed.
type RepoSettingsChangedPayload struct {
	RepoID   string               `json:"repoId"`
	Settings RepoSettingsSnapshot `json:"settings"`
}

// HostStatus mirrors githost.Status field for field: the four-kind actionability union, crossing the wire unchanged.
type HostStatus struct {
	Kind    string `json:"kind"`
	Path    string `json:"path,omitempty"`
	Version string `json:"version,omitempty"`
	Host    string `json:"host,omitempty"`
	Account string `json:"account,omitempty"`
	Reason  string `json:"reason,omitempty"`
}

func hostStatusFrom(s githost.Status) HostStatus {
	return HostStatus{Kind: s.Kind, Path: s.Path, Version: s.Version, Host: s.Host, Account: s.Account, Reason: s.Reason}
}

// ChangeRequestRecord mirrors githost.ChangeRequest camelCased at the wire, minus Mergeable and AutoMerge:
// those are ADE-only (git-ipc needs neither).
type ChangeRequestRecord struct {
	Number    int    `json:"number"`
	Title     string `json:"title"`
	URL       string `json:"url"`
	State     string `json:"state"`
	HeadRef   string `json:"headRef"`
	HeadSha   string `json:"headSha"`
	BaseRef   string `json:"baseRef"`
	UpdatedAt int64  `json:"updatedAt"`
	// Draft, ReviewDecision and ChecksState are set by the persisted index only.
	Draft          bool   `json:"draft,omitempty"`
	ReviewDecision string `json:"reviewDecision,omitempty"`
	ChecksState    string `json:"checksState,omitempty"`
	// CommentCount and Assignees are nil when the host does not say.
	CommentCount *int     `json:"commentCount,omitempty"`
	Assignees    []string `json:"assignees,omitempty"`
}

func changeRequestRecordFrom(p githost.ChangeRequest) ChangeRequestRecord {
	return ChangeRequestRecord{
		Number: p.Number, Title: p.Title, URL: p.URL, State: p.State,
		HeadRef: p.HeadRef, HeadSha: p.HeadSha, BaseRef: p.BaseRef, UpdatedAt: p.UpdatedAt,
		Draft: p.Draft, ReviewDecision: p.ReviewDecision, ChecksState: p.ChecksState,
		CommentCount: p.CommentCount, Assignees: p.Assignees,
	}
}

// ChangeRequestLookup mirrors @kira/git-ipc's discriminated union — both
// commit.resolveChangeRequests and branch.resolveChangeRequest answer this exact shape.
type ChangeRequestLookup struct {
	Kind           string                `json:"kind"` // "ok" | "disabled" | "unavailable"
	ChangeRequests []ChangeRequestRecord `json:"changeRequests,omitempty"`
	Status         *HostStatus           `json:"status,omitempty"`
}

func changeRequestLookupFrom(r gitsession.ChangeRequestLookup) ChangeRequestLookup {
	out := ChangeRequestLookup{Kind: r.Kind}
	if r.Kind == "ok" {
		crs := make([]ChangeRequestRecord, 0, len(r.ChangeRequests))
		for _, p := range r.ChangeRequests {
			crs = append(crs, changeRequestRecordFrom(p))
		}
		out.ChangeRequests = crs
	}
	if r.Status != nil {
		status := hostStatusFrom(*r.Status)
		out.Status = &status
	}
	return out
}

// CommitResolveChangeRequestsParams is commit.resolveChangeRequests's request.
type CommitResolveChangeRequestsParams struct {
	RepoID string `json:"repoId"`
	SHA    string `json:"sha"`
}

// BranchResolveChangeRequestParams is branch.resolveChangeRequest's request.
type BranchResolveChangeRequestParams struct {
	RepoID string `json:"repoId"`
	Branch string `json:"branch"`
}

// BranchChangeRequestIndexParams is branch.changeRequestIndex's request.
type BranchChangeRequestIndexParams struct {
	RepoID string `json:"repoId"`
}

// BranchChangeRequest is one head branch's newest cached change request.
type BranchChangeRequest struct {
	Name          string              `json:"name"`
	ChangeRequest ChangeRequestRecord `json:"changeRequest"`
}

// BranchChangeRequestIndexResult is the persisted change request index of a repository.
type BranchChangeRequestIndexResult struct {
	// Complete means every change request was ingested: a branch not listed has none.
	Complete bool `json:"complete"`
	// SyncedAt is the last sync, Unix milliseconds; 0 when never synced.
	SyncedAt int64                 `json:"syncedAt"`
	Branches []BranchChangeRequest `json:"branches"`
}

// BranchSyncChangeRequestsParams is branch.syncChangeRequests's request. Focused false only
// records that the window blurred; absent or true syncs now. Wait blocks until the run ends.
type BranchSyncChangeRequestsParams struct {
	RepoID  string `json:"repoId"`
	Focused *bool  `json:"focused,omitempty"`
	Wait    bool   `json:"wait,omitempty"`
}

// ChangeRequestBrowserUrlParams is changeRequest.browserUrl's request: hostHandlers.ts/proxyHandlers.ts answer changeRequest.openExternal by requesting it
// over the git socket, then open the URL in the host browser (the renderer never supplies a URL).
type ChangeRequestBrowserUrlParams struct {
	RepoID string `json:"repoId"`
	Number int    `json:"number"`
}

// ChangeRequestBrowserUrlResult mirrors `{url: string} | {url: null}`: URL is a pointer so `null` (github disabled, or no GitHub remote)
// round-trips as JSON null, not an empty string.
type ChangeRequestBrowserUrlResult struct {
	URL *string `json:"url"`
}

// GitHostInfoParams is gitHost.info's request.
type GitHostInfoParams struct {
	RepoID string `json:"repoId"`
}

// GitHostInfoResult is the host a repository resolves to under its current setting; Host is null
// when the setting is off or no provider matches the origin remote.
type GitHostInfoResult struct {
	Host *githost.Info `json:"host"`
}

// ChangeRequestReview is changeRequest.reviewState's "ok" payload.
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

// ChangeRequestReviewStateResult mirrors @kira/git-ipc's ChangeRequestReviewState. The embedded
// pointer flattens the ok payload and is omitted for every other kind.
type ChangeRequestReviewStateResult struct {
	Kind   string      `json:"kind"`
	Status *HostStatus `json:"status,omitempty"`
	*ChangeRequestReview
}

// ChangeRequestReviewStateParams is changeRequest.reviewState's request.
type ChangeRequestReviewStateParams struct {
	RepoID string `json:"repoId"`
	Branch string `json:"branch"`
	// Number > 0: the change request is known; the branch lookup is skipped.
	Number int `json:"number,omitempty"`
}

// ChangeRequestSubmitReviewParams is changeRequest.submitReview's request.
type ChangeRequestSubmitReviewParams struct {
	RepoID  string `json:"repoId"`
	Number  int    `json:"number"`
	Event   string `json:"event"`
	Body    string `json:"body"`
	HeadSha string `json:"headSha"`
}

// ChangeRequestCommentParams is changeRequest.comment's request.
type ChangeRequestCommentParams struct {
	RepoID string `json:"repoId"`
	Number int    `json:"number"`
	Body   string `json:"body"`
}

// ChangeRequestLineCommentParams is changeRequest.lineComment's request.
type ChangeRequestLineCommentParams struct {
	RepoID  string              `json:"repoId"`
	Number  int                 `json:"number"`
	Path    string              `json:"path"`
	Range   gitreview.LineRange `json:"range"`
	HeadSha string              `json:"headSha"` // the commit the caller reads; must be the host head
	Body    string              `json:"body"`
}

// ChangeRequestLineCommentResult mirrors @kira/git-ipc's ChangeRequestLineCommentResult.
type ChangeRequestLineCommentResult struct {
	Kind    string      `json:"kind"`
	Status  *HostStatus `json:"status,omitempty"`
	HeadSha string      `json:"headSha,omitempty"`
}

// ChangeRequestPostResult mirrors @kira/git-ipc's ChangeRequestPostResult.
type ChangeRequestPostResult struct {
	Kind   string      `json:"kind"`
	Status *HostStatus `json:"status,omitempty"`
}

func changeRequestPostResultFrom(r gitsession.ChangeRequestPost) ChangeRequestPostResult {
	out := ChangeRequestPostResult{Kind: r.Kind}
	if r.Status != nil {
		s := hostStatusFrom(*r.Status)
		out.Status = &s
	}
	return out
}

// worktree.list/preflight.worktreeAdd/preflight.worktreeRemove results are gitsession's/gitpreflight's wire-shaped types:
// no gitrpc-owned copy of shapes those packages already produce JSON-tagged.

// WorktreeListParams is worktree.list's request.
type WorktreeListParams struct {
	RepoID string `json:"repoId"`
}

// WorktreeListResult mirrors @kira/git-ipc's worktree.list result — `{worktrees:
// WorktreeEntry[]}`.
type WorktreeListResult struct {
	Worktrees []gitsession.WorktreeEntry `json:"worktrees"`
}

// PreflightWorktreeAddParams is preflight.worktreeAdd's request.
type PreflightWorktreeAddParams struct {
	RepoID     string `json:"repoId"`
	Path       string `json:"path"`
	Mode       string `json:"mode"` // "existingBranch" | "newBranch" | "detach"
	Branch     string `json:"branch,omitempty"`
	StartPoint string `json:"startPoint,omitempty"`
}

// PreflightWorktreeRemoveParams is preflight.worktreeRemove's request.
type PreflightWorktreeRemoveParams struct {
	RepoID string `json:"repoId"`
	Path   string `json:"path"`
}
