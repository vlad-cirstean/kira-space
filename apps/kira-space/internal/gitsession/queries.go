package gitsession

import (
	"bytes"
	"context"
	"errors"
	"fmt"
	"path/filepath"
	"strings"

	"golang.org/x/sync/errgroup"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/catfile"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
	"github.com/kirathecat/kira-studio/internal/fileservice"
)

// MaxPatchBytes caps one file's raw patch at 1 MiB; over it the patch never reaches ParseFileDiffBody and the
// wire answer is FileDiffBody's "tooLarge" arm, not a transport error.
const MaxPatchBytes = 1 << 20

// ErrParentIndexOutOfRange answers a parentIndex the caller could not have taken from a result's `parents`: a
// BadRequest (gitrpc maps it to E_BAD_REQUEST), never a silent clamp.
var ErrParentIndexOutOfRange = errors.New("gitsession: parentIndex is out of range")

// ErrFileNotInCommit answers a path outside sha's changed files: the webview only passes paths from the commit's
// own `files`, so this is a BadRequest (gitrpc maps it), never a silent empty diff.
var ErrFileNotInCommit = errors.New("gitsession: path is not one of this commit's changed files")

// ErrPathEscapesRoot refuses a path that resolves outside the repository root (gitrpc maps it to E_BAD_REQUEST);
// GoToTarget is the one place resolving a path against a worktree root.
var ErrPathEscapesRoot = errors.New("gitsession: path escapes the repository root")

func repoWorkingDir(s gitclient.RepoSummary) string {
	if s.IsBare {
		return s.GitDir
	}
	return s.Root
}

// runOne runs one read-only git spawn through the repo's read gate (Repo.Read, the bounded pool every read uses)
// and returns raw stdout, classifying a non-zero exit or spawn failure through gitclient.Classify.
func (e *RepoEntry) runOne(ctx context.Context, args []string) ([]byte, error) {
	var out []byte
	err := e.Repo.Read(ctx, func(ctx context.Context) error {
		res, rerr := gitclient.Run(ctx, e.Repo.Runner(), e.Repo.GitPath(), gitclient.Spec{
			Dir: repoWorkingDir(e.Summary), Args: args, ReadOnly: true,
		})
		if cerr := gitclient.Classify(ctx, args, res, rerr); cerr != nil {
			return cerr
		}
		out = res.Stdout
		return nil
	})
	return out, err
}

// runAllowingExit classifies through gitclient.Classify only when ExitCode is outside ok: merge-tree (0 or
// 1, a conflict prediction succeeded) and `rev-parse --verify` (0 or 1, a missing ref is an answer).
func (e *RepoEntry) runAllowingExit(ctx context.Context, args []string, ok ...int) (gitclient.Result, error) {
	var res gitclient.Result
	err := e.Repo.Read(ctx, func(ctx context.Context) error {
		r, rerr := gitclient.Run(ctx, e.Repo.Runner(), e.Repo.GitPath(), gitclient.Spec{
			Dir: repoWorkingDir(e.Summary), Args: args, ReadOnly: true, OKExits: ok,
		})
		res = r
		if rerr != nil {
			return gitclient.Classify(ctx, args, r, rerr)
		}
		for _, code := range ok {
			if r.ExitCode == code {
				return nil
			}
		}
		return gitclient.Classify(ctx, args, r, nil)
	})
	return res, err
}

// allRecords frames raw through RecordSplitter and returns every complete record: the diff-tree spawns' framing,
// which (unlike oneRecord) yields a variable count.
func allRecords(raw []byte) ([][]byte, error) {
	splitter := porcelain.NewRecordSplitter(0)
	recs, err := splitter.Push(raw)
	if err != nil {
		return nil, err
	}
	if flushed := splitter.Flush(); flushed != nil {
		return nil, fmt.Errorf("gitsession: unterminated trailing bytes: %q", flushed)
	}
	return recs, nil
}

// runRecords runs one read-only spawn and splits stdout into records: the runOne+allRecords shape shared by every
// diff-tree/name-status/ls-tree spawn here.
func (e *RepoEntry) runRecords(ctx context.Context, args []string) ([][]byte, error) {
	raw, err := e.runOne(ctx, args)
	if err != nil {
		return nil, err
	}
	return allRecords(raw)
}

// fileChanges runs a name-status spawn and parses it: the shared file-list query of CommitDetail, RangeFiles, StashShow and WorkingDetail.
func (e *RepoEntry) fileChanges(ctx context.Context, nameStatusArgs []string) ([]porcelain.FileChange, error) {
	recs, err := e.runRecords(ctx, nameStatusArgs)
	if err != nil {
		return nil, err
	}
	return porcelain.ParseNameStatusRecords(recs)
}

// stashUntrackedPaths turns a stash's untracked ls-tree records into paths: the third leg shared by StashShow and
// the stash-pop preflight.
func (e *RepoEntry) stashUntrackedPaths(ctx context.Context, untrackedSha string) ([]string, error) {
	recs, err := e.runRecords(ctx, porcelain.StashUntrackedLsTreeArgs(untrackedSha))
	if err != nil {
		return nil, err
	}
	paths := make([]string, len(recs))
	for i, r := range recs {
		paths[i] = string(r)
	}
	return paths, nil
}

// resolveFrom validates parentIndex against parents (a root commit has none and is valid only at 0, diffed against
// the empty tree) and returns the `from` a diff-tree spawn needs; nil selects --root.
func resolveFrom(parents []string, parentIndex int) (*string, error) {
	if len(parents) == 0 {
		if parentIndex != 0 {
			return nil, ErrParentIndexOutOfRange
		}
		return nil, nil
	}
	if parentIndex < 0 || parentIndex >= len(parents) {
		return nil, ErrParentIndexOutOfRange
	}
	p := parents[parentIndex]
	return &p, nil
}

// CommitDetail runs the metadata `show` first (parents drive the diffs), then the body/signature `show` and two
// diff-tree calls concurrently: three of four read slots, not fifteen processes for five details. Cached; dropped per sha:parentIndex or whole on refsChanged.
func (e *RepoEntry) CommitDetail(ctx context.Context, sha string, parentIndex int) (porcelain.CommitDetail, error) {
	if cached, ok := e.detail.get(sha, parentIndex); ok {
		return cached, nil
	}
	// Read before every spawn below (see cacheGeneration).
	gen := e.cacheGeneration()

	metaRaw, err := e.runOne(ctx, porcelain.ShowMetadataArgs(sha))
	if err != nil {
		return porcelain.CommitDetail{}, err
	}
	// LogFormat is NUL-delimited field to field, so ShowMetadataArgs' single record does not fit oneRecord's
	// one-delimiter split; ParseLogRecordFromRaw splits on a fixed field count.
	meta, err := porcelain.ParseLogRecordFromRaw(metaRaw)
	if err != nil {
		return porcelain.CommitDetail{}, err
	}

	from, err := resolveFrom(meta.Parents, parentIndex)
	if err != nil {
		return porcelain.CommitDetail{}, err
	}

	var (
		sig      porcelain.CommitSignature
		trailers []porcelain.CommitTrailer
		body     string
		files    []porcelain.FileChange
		g        errgroup.Group
	)
	g.Go(func() error {
		raw, rerr := e.runOne(ctx, porcelain.ShowBodyAndSignatureArgs(sha))
		if rerr != nil {
			return rerr
		}
		sig, trailers, body, rerr = porcelain.ParseShowBodyAndSignature(raw)
		return rerr
	})
	g.Go(func() error {
		var ferr error
		files, ferr = e.fileChanges(ctx, porcelain.NameStatusArgs(from, sha))
		return ferr
	})
	if err := g.Wait(); err != nil {
		return porcelain.CommitDetail{}, err
	}

	// The parsers return nil for "none" (root commit, no trailers, no ref) but the wire declares all four arrays
	// non-null: a null decoration crashed the commit-meta render.
	detail := porcelain.CommitDetail{
		SHA: meta.SHA, Parents: nonNil(meta.Parents), Author: meta.Author, Committer: meta.Committer,
		Subject: meta.Subject, Body: body, Trailers: nonNil(trailers), Signature: sig,
		Decoration: nonNil(meta.Decoration), ParentIndex: parentIndex,
		Files: nonNil(files),
	}
	if e.cacheGeneration() == gen {
		e.detail.set(sha, parentIndex, detail)
	}
	return detail, nil
}

// FileDiffResult is the commit.fileDiff wire result, matching @kira/git-ipc's 'commit.fileDiff' field for field.
type FileDiffResult struct {
	SHA         string                 `json:"sha"`
	ParentIndex int                    `json:"parentIndex"`
	BaseSHA     *string                `json:"baseSha"` // no omitempty: null for a root commit, present either way
	Change      porcelain.FileChange   `json:"change"`
	Body        porcelain.FileDiffBody `json:"body"`

	// RawPatchBytes is the raw patch size the diff-tree spawn produced (or the size recorded on a cache hit), never
	// marshaled: gitrpc's encoded-size guard uses it to report the real size in a tooLarge body without re-running the spawn.
	RawPatchBytes int64 `json:"-"`
}

// FileDiff is commit.fileDiff: baseSha/change come from the cached CommitDetail (no second show/diff-tree pair),
// then the per-file patch, cached by <baseSha>:<sha>:<path> since two tree oids and a path fix it forever.
func (e *RepoEntry) FileDiff(ctx context.Context, sha, path, originalPath string, parentIndex int) (FileDiffResult, error) {
	detail, err := e.CommitDetail(ctx, sha, parentIndex)
	if err != nil {
		return FileDiffResult{}, err
	}

	var change *porcelain.FileChange
	for i := range detail.Files {
		if detail.Files[i].Path == path {
			change = &detail.Files[i]
			break
		}
	}
	if change == nil {
		return FileDiffResult{}, ErrFileNotInCommit
	}

	var baseSHA *string
	if len(detail.Parents) > 0 {
		p := detail.Parents[parentIndex]
		baseSHA = &p
	}
	baseKey := ""
	if baseSHA != nil {
		baseKey = *baseSHA
	}

	if body, rawBytes, ok := e.diff.get(baseKey, detail.SHA, path); ok {
		return FileDiffResult{
			SHA: sha, ParentIndex: parentIndex, BaseSHA: baseSHA, Change: *change,
			Body: body, RawPatchBytes: rawBytes,
		}, nil
	}

	var origPtr *string
	if change.OriginalPath != nil {
		origPtr = change.OriginalPath
	} else if originalPath != "" {
		origPtr = &originalPath
	}
	raw, err := e.runOne(ctx, porcelain.FileDiffArgs(baseSHA, detail.SHA, path, origPtr))
	if err != nil {
		return FileDiffResult{}, err
	}

	var body porcelain.FileDiffBody
	if int64(len(raw)) > MaxPatchBytes {
		body = porcelain.FileDiffBody{Kind: porcelain.BodyTooLarge, Bytes: int64(len(raw)), LimitBytes: MaxPatchBytes}
	} else {
		parsed, perr := porcelain.ParseFileDiffBody(raw)
		if perr != nil {
			return FileDiffResult{}, perr
		}
		body, err = e.resolveParsedBody(ctx, parsed)
		if err != nil {
			return FileDiffResult{}, err
		}
	}
	e.diff.set(baseKey, detail.SHA, path, body, int64(len(raw)))
	return FileDiffResult{
		SHA: sha, ParentIndex: parentIndex, BaseSHA: baseSHA, Change: *change,
		Body: body, RawPatchBytes: int64(len(raw)),
	}, nil
}

// resolveParsedBody turns porcelain's narrower ParsedBody into the wire FileDiffBody: a binary arm's byte counts
// need a cat-file round trip, which a pure parser cannot do.
func (e *RepoEntry) resolveParsedBody(ctx context.Context, parsed porcelain.ParsedBody) (porcelain.FileDiffBody, error) {
	switch parsed.Kind {
	case porcelain.ParsedText:
		return porcelain.FileDiffBody{Kind: porcelain.BodyText, Hunks: parsed.Hunks}, nil
	case porcelain.ParsedEmpty:
		return porcelain.FileDiffBody{Kind: porcelain.BodyEmpty, Reason: parsed.EmptyReason}, nil
	case porcelain.ParsedLFSPointer:
		return porcelain.FileDiffBody{Kind: porcelain.BodyLFSPointer, OID: parsed.LFSOID, Bytes: parsed.LFSBytes}, nil
	case porcelain.ParsedBinary:
		oldBytes, err := e.blobSizeOrNil(ctx, parsed.OldOID)
		if err != nil {
			return porcelain.FileDiffBody{}, err
		}
		newBytes, err := e.blobSizeOrNil(ctx, parsed.NewOID)
		if err != nil {
			return porcelain.FileDiffBody{}, err
		}
		return porcelain.FileDiffBody{Kind: porcelain.BodyBinary, OldBytes: oldBytes, NewBytes: newBytes}, nil
	default:
		return porcelain.FileDiffBody{}, fmt.Errorf("gitsession: unexpected parsed body kind %q", parsed.Kind)
	}
}

// blobSizeOrNil looks up oid's size via --batch-check alone; nil, not an error, for a missing object (the all-zero
// oid of a new or deleted binary's pre/post image), where the wire's oldBytes/newBytes are `undefined`.
func (e *RepoEntry) blobSizeOrNil(ctx context.Context, oid string) (*int64, error) {
	session := e.CatFile()
	if session == nil {
		return nil, ErrRepoTornDown
	}
	info, err := session.Check(ctx, oid)
	if err != nil {
		if errors.Is(err, catfile.ErrMissing) {
			return nil, nil
		}
		return nil, err
	}
	size := info.Size
	return &size, nil
}

// BlobResult is the file.read wire result, matching @kira/git-ipc's 'file.read' union.
type BlobResult struct {
	Kind       string `json:"kind"` // "found" | "missing" | "binary" | "tooLarge"
	Content    string `json:"content,omitempty"`
	Bytes      int64  `json:"bytes,omitempty"`
	LimitBytes int64  `json:"limitBytes,omitempty"`
}

// binarySniffWindow is the NUL-in-the-first-8-KiB binary sniff window (upstream's rule).
const binarySniffWindow = 8192

func looksBinary(content []byte) bool {
	n := len(content)
	if n > binarySniffWindow {
		n = binarySniffWindow
	}
	return bytes.IndexByte(content[:n], 0) >= 0
}

// Blob is file.read: `<rev>:<path>` through the cat-file batch session, or the one-shot fallback when path contains a
// newline (the batch protocol cannot express it). Text only: a binary blob is refused, since the only consumer is a read-only text document.
func (e *RepoEntry) Blob(ctx context.Context, rev, path string) (BlobResult, error) {
	full := rev + ":" + path
	session := e.CatFile()
	if session == nil {
		return BlobResult{}, ErrRepoTornDown
	}
	var info catfile.ObjectInfo
	var content []byte
	var err error
	// A newline in `full` desyncs the one-line-in/one-line-out cat-file session: the leftover response answers the next
	// caller silently (breaker never trips). rev is client-supplied and validRefArg only rejects empty and leading "-".
	if strings.ContainsRune(full, '\n') {
		info, content, err = session.ReadOneShot(ctx, full)
	} else {
		info, content, err = session.Read(ctx, full)
	}
	if err != nil {
		if errors.Is(err, catfile.ErrMissing) {
			return BlobResult{Kind: "missing"}, nil
		}
		if errors.Is(err, catfile.ErrTooLarge) {
			return BlobResult{Kind: "tooLarge", Bytes: info.Size, LimitBytes: catfile.DefaultMaxBlobBytes}, nil
		}
		return BlobResult{}, err
	}
	if looksBinary(content) {
		return BlobResult{Kind: "binary"}, nil
	}
	return BlobResult{Kind: "found", Content: string(content)}, nil
}

// GoToTarget is the file.goToTarget wire result, matching @kira/git-ipc's 'file.goToTarget' union.
type GoToTarget struct {
	Kind    string `json:"kind"` // "live" | "historical" | "unavailable"
	AbsPath string `json:"absPath,omitempty"`
	// Hunks is the drift-hunks handoff, deliberately not omitempty: the extension checks `hunks !== null`.
	// Meaningful only for "live"; null on other arms.
	Hunks  []porcelain.DiffHunk `json:"hunks"`
	Rev    string               `json:"rev,omitempty"`
	Path   string               `json:"path,omitempty"`
	Reason string               `json:"reason,omitempty"` // unavailable: "notInRevision" | "binary" | "tooLarge"
}

// GoToTarget decides in order: bare repo is historical; a path on disk is live (re-mapped by worktreeDiff); else the
// object database picks historical or unavailable. Never consults HEAD, index or reachability.
func (e *RepoEntry) GoToTarget(ctx context.Context, rev, path string) (GoToTarget, error) {
	root := e.Summary.Root
	if e.Summary.IsBare || root == "" {
		return e.historicalOrUnavailable(ctx, rev, path)
	}

	abs := filepath.Join(root, path)
	rel, err := filepath.Rel(root, abs)
	if err != nil || rel == ".." || strings.HasPrefix(rel, ".."+string(filepath.Separator)) {
		return GoToTarget{}, ErrPathEscapesRoot
	}
	if _, statErr := fileservice.Host().Stat(abs); statErr == nil {
		hunks := e.worktreeDiff(ctx, rev, path)
		return GoToTarget{Kind: "live", AbsPath: abs, Hunks: hunks}, nil
	}
	return e.historicalOrUnavailable(ctx, rev, path)
}

// BlameLine: who last touched path's line in the working tree (empty rev) or blob at rev. Uncached (no stable key
// for a working-tree answer). path resolves against the repo root; an escape gives ErrPathEscapesRoot.
func (e *RepoEntry) BlameLine(ctx context.Context, rev, path string, line int) (porcelain.BlameLine, error) {
	return e.blameLine(ctx, e.Summary.Root, rev, path, line)
}

// BlameLineIn blames path's line in the working tree of dir, a worktree of this repo (a task
// branch's linked worktree). Same escape check as BlameLine, against dir.
func (e *RepoEntry) BlameLineIn(ctx context.Context, dir, path string, line int) (porcelain.BlameLine, error) {
	return e.blameLine(ctx, dir, "", path, line)
}

func (e *RepoEntry) blameLine(ctx context.Context, dir, rev, path string, line int) (porcelain.BlameLine, error) {
	abs := filepath.Join(dir, path)
	rel, err := filepath.Rel(dir, abs)
	if err != nil || rel == ".." || strings.HasPrefix(rel, ".."+string(filepath.Separator)) {
		return porcelain.BlameLine{}, ErrPathEscapesRoot
	}
	raw, err := e.runOneInDir(ctx, dir, porcelain.BlameLineArgs(rev, rel, line))
	if err != nil {
		return porcelain.BlameLine{}, err
	}
	return porcelain.ParseBlameLine(raw)
}

func (e *RepoEntry) historicalOrUnavailable(ctx context.Context, rev, path string) (GoToTarget, error) {
	blob, err := e.Blob(ctx, rev, path)
	if err != nil {
		return GoToTarget{}, err
	}
	switch blob.Kind {
	case "missing":
		return GoToTarget{Kind: "unavailable", Reason: "notInRevision"}, nil
	case "binary":
		return GoToTarget{Kind: "unavailable", Reason: "binary"}, nil
	case "tooLarge":
		return GoToTarget{Kind: "unavailable", Reason: "tooLarge"}, nil
	default: // "found"
		return GoToTarget{Kind: "historical", Rev: e.commitOID(ctx, rev), Path: path}, nil
	}
}

// commitOID pins rev to the full commit id it names now, so a tab opened on a branch or tag keeps
// that commit's bytes; rev itself when it does not peel to a commit.
func (e *RepoEntry) commitOID(ctx context.Context, rev string) string {
	raw, err := e.runOne(ctx, []string{"rev-parse", "--verify", "-q", "--end-of-options", rev + "^{commit}"})
	if oid := strings.TrimSpace(string(raw)); err == nil && oid != "" {
		return oid
	}
	return rev
}

// worktreeDiff is the drift re-map spawn, uncached (changes per keystroke). Never errors: a failed spawn,
// oversize patch or parse failure answers nil hunks (do not re-map) so "Go to file" never fails.
func (e *RepoEntry) worktreeDiff(ctx context.Context, rev, path string) []porcelain.DiffHunk {
	raw, err := e.runOne(ctx, porcelain.WorktreeDiffArgs(rev, path))
	if err != nil || len(raw) == 0 || int64(len(raw)) > MaxPatchBytes {
		return nil
	}
	if porcelain.HasDeletedPostImage(raw) {
		return nil
	}
	parsed, err := porcelain.ParseFileDiffBody(raw)
	if err != nil || parsed.Kind != porcelain.ParsedText {
		return nil
	}
	return parsed.Hunks
}
