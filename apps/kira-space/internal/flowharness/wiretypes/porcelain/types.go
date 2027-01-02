// Package porcelain is the test copy of the wire types of
// apps/kira-space/internal/gitclient/porcelain.
package porcelain

type BlameLine struct {
	SHA               string `json:"sha"`
	Author            string `json:"author"`
	AuthorTimeSeconds int64  `json:"authorTimeSeconds"`
	Summary           string `json:"summary"`
}

type DiffLineKind string

type DiffLine struct {
	Kind           DiffLineKind `json:"kind"`
	Text           string       `json:"text"`
	OldLine        *int         `json:"oldLine,omitempty"`
	NewLine        *int         `json:"newLine,omitempty"`
	NoNewlineAtEof bool         `json:"noNewlineAtEof"`
}

type DiffHunk struct {
	OldStart int        `json:"oldStart"`
	OldLines int        `json:"oldLines"`
	NewStart int        `json:"newStart"`
	NewLines int        `json:"newLines"`
	Heading  string     `json:"heading"`
	Lines    []DiffLine `json:"lines"`
}

type FileDiffBodyKind string

type FileDiffBody struct {
	Kind       FileDiffBodyKind `json:"kind"`
	Hunks      []DiffHunk       `json:"hunks,omitempty"`
	OldBytes   *int64           `json:"oldBytes,omitempty"`
	NewBytes   *int64           `json:"newBytes,omitempty"`
	OID        string           `json:"oid,omitempty"`
	Bytes      int64            `json:"bytes,omitempty"`
	LimitBytes int64            `json:"limitBytes,omitempty"`
	Reason     string           `json:"reason,omitempty"`
}

type FileChangeKind string

type FileChange struct {
	Kind         FileChangeKind `json:"kind"`
	Path         string         `json:"path"`
	OriginalPath *string        `json:"originalPath,omitempty"`
	Similarity   *int           `json:"similarity,omitempty"`
}

type TagAnnotation struct {
	Tagger  string `json:"tagger"`
	Date    int64  `json:"date"`
	Subject string `json:"subject"`
	Body    string `json:"body"`
}

type RefRow struct {
	Refname        string         `json:"refname"`
	Kind           string         `json:"kind"`
	ShortName      string         `json:"shortName"`
	ObjectID       string         `json:"objectId"`
	PeeledObjectID *string        `json:"peeledObjectId,omitempty"`
	Upstream       *string        `json:"upstream,omitempty"`
	Track          any            `json:"track,omitempty"`
	CommitterDate  int64          `json:"committerDate"`
	IsHead         bool           `json:"isHead"`
	CheckedOutIn   *string        `json:"checkedOutIn,omitempty"`
	Annotation     *TagAnnotation `json:"annotation,omitempty"`
}

type SignatureStatus string

type CommitSignature struct {
	Status SignatureStatus `json:"status"`
	Signer string          `json:"signer"`
}

type CommitTrailer struct {
	Token string `json:"token"`
	Value string `json:"value"`
}

type CommitDetail struct {
	SHA         string          `json:"sha"`
	Parents     []string        `json:"parents"`
	Author      CommitIdentity  `json:"author"`
	Committer   CommitIdentity  `json:"committer"`
	Subject     string          `json:"subject"`
	Body        string          `json:"body"`
	Trailers    []CommitTrailer `json:"trailers"`
	Signature   CommitSignature `json:"signature"`
	Decoration  []DecorationRef `json:"decoration"`
	ParentIndex int             `json:"parentIndex"`
	Files       []FileChange    `json:"files"`
}

type StashEntry struct {
	Index             int     `json:"index"`
	Sha               string  `json:"sha"`
	BaseSha           string  `json:"baseSha"`
	BaseSubject       string  `json:"baseSubject"`
	IndexSha          string  `json:"indexSha"`
	UntrackedSha      *string `json:"untrackedSha,omitempty"`
	Message           string  `json:"message"`
	Branch            *string `json:"branch"`
	Timestamp         int64   `json:"timestamp"`
	FileCount         int     `json:"fileCount"`
	IncludedUntracked bool    `json:"includedUntracked"`
}

type CommitIdentity struct {
	Name      string `json:"name"`
	Email     string `json:"email"`
	Timestamp int64  `json:"timestamp"`
}

type DecorationRefKind string

type DecorationRef struct {
	Kind   DecorationRefKind `json:"kind"`
	Name   string            `json:"name,omitempty"`
	IsHead bool              `json:"isHead"`
	Index  int               `json:"index"`
}

const UncommittedBlameSHA = "0000000000000000000000000000000000000000"
const BranchListFormat = "%(refname)%00%(committerdate:unix)%00%(authorname)%00%(authoremail:trim)%00%(upstream:short)%00%(worktreepath)%00%(HEAD)%00%(contents:subject)%00"
const LineContext DiffLineKind = "context"
const LineAdd DiffLineKind = "add"
const LineDel DiffLineKind = "del"
const BodyText FileDiffBodyKind = "text"
const BodyBinary FileDiffBodyKind = "binary"
const BodyLFSPointer FileDiffBodyKind = "lfsPointer"
const BodyTooLarge FileDiffBodyKind = "tooLarge"
const BodyEmpty FileDiffBodyKind = "empty"
const FileAdded FileChangeKind = "added"
const FileModified FileChangeKind = "modified"
const FileDeleted FileChangeKind = "deleted"
const FileRenamed FileChangeKind = "renamed"
const FileCopied FileChangeKind = "copied"
const FileTypeChanged FileChangeKind = "typeChanged"
const FileUnmerged FileChangeKind = "unmerged"
const InventoryFormat = "%(refname)%00%(objectname)%00%(committerdate:unix)%00%(authorname)%00%(authoremail:trim)%00%(worktreepath)%00%(upstream)%00%(upstream:track)%00"
const SnapshotFormat = "%(refname)%00%(objectname)%00%(worktreepath)%00%(upstream)%00"
const LogFormat = "%H%x00%P%x00%an%x00%ae%x00%at%x00%cn%x00%ce%x00%ct%x00%D%x00%s"
const FieldCount = 10
const ScanFormat = "%H%x00%P%x00%an%x00%ae%x00%at%x00%cn%x00%ce%x00%ct%x00%D%x00%s%x00%b"
const ScanFieldCount = 11
const RefsFormat = "%(refname)%00%(objectname)%00%(objecttype)%00%(upstream)%00%(upstream:track)%00%(committerdate:unix)%00%(HEAD)%00%(*objectname)%00%(worktreepath)%00%(taggername)%00%(taggerdate:unix)%00"
const TagRefsFormat = "%(refname)%00%(objectname)%00%(objecttype)%00%(upstream)%00%(upstream:track)%00%(committerdate:unix)%00%(HEAD)%00%(*objectname)%00%(worktreepath)%00%(taggername)%00%(taggerdate:unix)%00%(contents:subject)%00%(contents:body)%00"
const StashFormat = "%gd%x1f%H%x1f%P%x1f%at%x1f%gs"
const DecorationBranch DecorationRefKind = "branch"
const DecorationRemoteBranch DecorationRefKind = "remoteBranch"
const DecorationTag DecorationRefKind = "tag"
const DecorationHead DecorationRefKind = "head"
const DecorationStash DecorationRefKind = "stash"
