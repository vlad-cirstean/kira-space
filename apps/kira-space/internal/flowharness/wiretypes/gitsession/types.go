// Package gitsession is the test copy of the wire types of apps/kira-space/internal/gitsession.
package gitsession

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/gitclient"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/gitops"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/gitpreflight"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/gitreview"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/porcelain"
)

type CommentEntry struct {
	ID        string                  `json:"id"`
	Path      string                  `json:"path"`
	Range     gitreview.LineRange     `json:"range"`
	Body      string                  `json:"body"`
	Anchor    gitreview.CommentAnchor `json:"anchor"`
	AnchorSHA string                  `json:"anchorSha"`
	CreatedAt int64                   `json:"createdAt"`
	Kind      string                  `json:"kind"`
	State     string                  `json:"state"`
	Replies   []CommentReply          `json:"replies"`
	SentAt    *int64                  `json:"sentAt"`
	Origin    string                  `json:"origin"`
}

type CommentReply struct {
	ID     string `json:"id"`
	Author string `json:"author"`
	Body   string `json:"body"`
	At     int64  `json:"at"`
}

type CommentListResult struct {
	At       string         `json:"at"`
	Comments []CommentEntry `json:"comments"`
}

type AutoFetchEvent struct {
	RepoID    string                        `json:"repoId"`
	AutoFetch *gitpreflight.AutoFetchStatus `json:"autoFetch"`
}

type Event struct {
	RepoID string `json:"repoId"`
	Kind   string `json:"kind"`
}

type ReviewFileStatus struct {
	Kind               string  `json:"kind"`
	ChangedSinceReview bool    `json:"changedSinceReview"`
	ReviewedAt         *int64  `json:"reviewedAt,omitempty"`
	ReviewedAtSHA      *string `json:"reviewedAtSha,omitempty"`
}

type ReviewFileEntry struct {
	Change porcelain.FileChange `json:"change"`
	Review ReviewFileStatus     `json:"review"`
}

type RangeFilesResult struct {
	BranchTip string            `json:"branchTip"`
	MergeBase string            `json:"mergeBase"`
	Files     []ReviewFileEntry `json:"files"`
}

type ReviewFileDiffResult struct {
	Path           string                 `json:"path"`
	DeltaSource    string                 `json:"deltaSource"`
	Body           porcelain.FileDiffBody `json:"body"`
	ReviewedRanges []gitreview.LineRange  `json:"reviewedRanges"`
	LineCount      int                    `json:"lineCount"`
	ReviewedAtSHA  *string                `json:"reviewedAtSha"`
}

type ReviewSnapshotResult struct {
	Kind          string  `json:"kind"`
	Text          *string `json:"text"`
	ReviewedAtSHA *string `json:"reviewedAtSha"`
}

type OpRequest struct {
	Kind                string   `json:"kind"`
	Target              string   `json:"target,omitempty"`
	Mode                string   `json:"mode,omitempty"`
	DiscardLocalChanges bool     `json:"discardLocalChanges,omitempty"`
	AutoStash           bool     `json:"autoStash,omitempty"`
	Name                string   `json:"name,omitempty"`
	StartPoint          string   `json:"startPoint,omitempty"`
	Checkout            bool     `json:"checkout,omitempty"`
	Track               *string  `json:"track,omitempty"`
	Force               bool     `json:"force"`
	From                string   `json:"from,omitempty"`
	To                  string   `json:"to,omitempty"`
	Message             *string  `json:"message,omitempty"`
	IncludeUntracked    bool     `json:"includeUntracked,omitempty"`
	KeepIndex           bool     `json:"keepIndex,omitempty"`
	Paths               []string `json:"paths,omitempty"`
	Sha                 string   `json:"sha,omitempty"`
	Index               int      `json:"index,omitempty"`
	RestoreIndex        bool     `json:"restoreIndex,omitempty"`
	Branch              string   `json:"branch,omitempty"`
	ConfirmToken        *string  `json:"confirmToken,omitempty"`
	Path                string   `json:"path,omitempty"`
}

type OpError struct {
	Kind    string `json:"kind"`
	Message string `json:"message"`
}

type OpResult struct {
	OK         bool                              `json:"ok"`
	Error      *OpError                          `json:"error,omitempty"`
	Head       gitclient.HeadState               `json:"head"`
	InProgress *gitpreflight.InProgressOperation `json:"inProgress"`
}

type FileDiffResult struct {
	SHA         string                 `json:"sha"`
	ParentIndex int                    `json:"parentIndex"`
	BaseSHA     *string                `json:"baseSha"`
	Change      porcelain.FileChange   `json:"change"`
	Body        porcelain.FileDiffBody `json:"body"`
}

type BlobResult struct {
	Kind       string `json:"kind"`
	Content    string `json:"content,omitempty"`
	Bytes      int64  `json:"bytes,omitempty"`
	LimitBytes int64  `json:"limitBytes,omitempty"`
}

type GoToTarget struct {
	Kind    string               `json:"kind"`
	AbsPath string               `json:"absPath,omitempty"`
	Hunks   []porcelain.DiffHunk `json:"hunks"`
	Rev     string               `json:"rev,omitempty"`
	Path    string               `json:"path,omitempty"`
	Reason  string               `json:"reason,omitempty"`
}

type RefsResult struct {
	Branches       []porcelain.RefRow  `json:"branches"`
	RemoteBranches []porcelain.RefRow  `json:"remoteBranches"`
	Tags           []porcelain.RefRow  `json:"tags"`
	Head           gitclient.HeadState `json:"head"`
}

type RemoteOpParams struct {
	Kind              string  `json:"kind"`
	Remote            string  `json:"remote"`
	Branch            string  `json:"branch,omitempty"`
	SetUpstream       bool    `json:"setUpstream,omitempty"`
	Prune             bool    `json:"prune,omitempty"`
	PruneTags         bool    `json:"pruneTags,omitempty"`
	Strategy          string  `json:"strategy,omitempty"`
	RebaseMerges      bool    `json:"rebaseMerges,omitempty"`
	ExpectedRemoteTip *string `json:"expectedRemoteTip,omitempty"`
	PlainForce        bool    `json:"plainForce,omitempty"`
	ConfirmToken      string  `json:"confirmToken,omitempty"`
	RemoteBranch      string  `json:"remoteBranch,omitempty"`
}

type RemoteOpError struct {
	Kind          string  `json:"kind"`
	Message       string  `json:"message"`
	RemoteMessage *string `json:"remoteMessage,omitempty"`
}

type RemoteOpResult struct {
	OK         bool                              `json:"ok"`
	Error      *RemoteOpError                    `json:"error,omitempty"`
	Updates    []gitops.RefUpdate                `json:"updates"`
	Head       gitclient.HeadState               `json:"head"`
	InProgress *gitpreflight.InProgressOperation `json:"inProgress"`
}

type RemoteProgress struct {
	RepoID  string `json:"repoId"`
	Phase   string `json:"phase"`
	Percent *int   `json:"percent,omitempty"`
	Done    *int   `json:"done,omitempty"`
	Total   *int   `json:"total,omitempty"`
	Remote  bool   `json:"remote"`
}

type ReviewRemovedEntry struct {
	ID            string               `json:"id"`
	Origin        string               `json:"origin"`
	Path          string               `json:"path"`
	ReviewedAt    int64                `json:"reviewedAt"`
	ReviewedAtSHA string               `json:"reviewedAtSha"`
	ContentKind   string               `json:"contentKind"`
	Range         *gitreview.LineRange `json:"range"`
	Text          *string              `json:"text"`
	Truncated     bool                 `json:"truncated"`
	RemovedAt     int64                `json:"removedAt"`
}

type ReviewRemovedResult struct {
	Entries []ReviewRemovedEntry `json:"entries"`
}

type StashShowResult struct {
	SHA     string                 `json:"sha"`
	Changes []porcelain.FileChange `json:"changes"`
}

type WorktreeLockInfo struct {
	Reason string `json:"reason"`
}

type WorktreePrunableInfo struct {
	Reason string `json:"reason"`
}

type WorktreeEntry struct {
	Path          string                `json:"path"`
	Head          *string               `json:"head"`
	Branch        *string               `json:"branch"`
	IsBare        bool                  `json:"isBare"`
	IsDetached    bool                  `json:"isDetached"`
	IsMain        bool                  `json:"isMain"`
	IsCurrent     bool                  `json:"isCurrent"`
	Locked        *WorktreeLockInfo     `json:"locked"`
	Prunable      *WorktreePrunableInfo `json:"prunable"`
	OpenElsewhere bool                  `json:"openElsewhere"`
}

const MaxPatchBytes = 1048576
const GitStdoutTail = 2097152
const TrashKeepMarker = ".kira-keep"
