package codeworkspace

import (
	"context"
	"errors"
	"fmt"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/catfile"
	"github.com/kirathecat/kira-studio/internal/fileservice"
)

// DiffSide is one side of a HEAD-vs-worktree diff, classified like FileContent.
type DiffSide struct {
	Kind       string `json:"kind"` // found | binary | tooLarge | missing | unchanged
	Text       string `json:"text"`
	Bytes      int    `json:"bytes"`
	LimitBytes int    `json:"limitBytes"`
	// Stat identifies the worktree side and Oid the HEAD blob; a caller passes them back as
	// DiffGate to skip re-reading an unchanged side.
	Stat *FileStat `json:"stat,omitempty"`
	Oid  string    `json:"oid,omitempty"`
}

// DiffGate carries what a caller already holds; a matching side answers kind "unchanged" with no
// text.
type DiffGate struct {
	WorktreeStat *FileStat
	HeadOid      string
}

// DiffContent is ReadDiff's wire shape; with no status field, the two sides say it (HEAD missing:
// added, worktree missing: deleted).
type DiffContent struct {
	Path     string   `json:"path"`
	Language string   `json:"language"`
	Head     DiffSide `json:"head"`
	Worktree DiffSide `json:"worktree"`
	// ContentHash identifies Worktree; set only by the uncommitted review read, so the server can
	// refuse a mark built on unseen content.
	ContentHash string `json:"contentHash,omitempty"`
}

func ReadDiffGated(ctx context.Context, s *Session, relPath string, gate DiffGate) (DiffContent, error) {
	cf, err := s.catfileSession()
	if err != nil {
		return DiffContent{}, fmt.Errorf("codeworkspace: read diff HEAD side: %w", err)
	}
	return readDiffAt(ctx, cf, s.Root, "HEAD", relPath, gate)
}

// ReadDiffAt is ReadDiffGated over an explicit root and revision, ungated; a linked worktree
// passes its own tip, as "HEAD" is the main checkout's.
func ReadDiffAt(ctx context.Context, cf *catfile.Session, root, headRev, relPath string) (DiffContent, error) {
	return readDiffAt(ctx, cf, root, headRev, relPath, DiffGate{})
}

// ReadWorktreeSide reads relPath from the worktree alone, classified as a diff's worktree side; the
// HEAD side is never touched.
func ReadWorktreeSide(files *fileservice.Service, relPath string) (DiffSide, error) {
	if _, err := files.Path(relPath); err != nil {
		return DiffSide{}, fmt.Errorf("codeworkspace: read worktree side: %w", err)
	}
	w, err := ReadFileIf(files, relPath, nil)
	if err != nil {
		return DiffSide{}, fmt.Errorf("codeworkspace: read worktree side: %w", err)
	}
	return DiffSide{Kind: w.Kind, Text: w.Text, Bytes: w.Bytes, LimitBytes: w.LimitBytes, Stat: w.Stat}, nil
}

func readDiffAt(ctx context.Context, cf *catfile.Session, root, headRev, relPath string, gate DiffGate) (DiffContent, error) {
	files, err := Files(root)
	if err != nil {
		return DiffContent{}, fmt.Errorf("codeworkspace: read diff: %w", err)
	}
	if _, err := files.Path(relPath); err != nil {
		return DiffContent{}, fmt.Errorf("codeworkspace: read diff: %w", err)
	}

	worktree, err := ReadFileIf(files, relPath, gate.WorktreeStat)
	if err != nil {
		return DiffContent{}, fmt.Errorf("codeworkspace: read diff worktree side: %w", err)
	}

	head := DiffSide{Kind: "missing", LimitBytes: MaxReadBytes}
	if headRev != "" {
		head, err = readHeadSide(ctx, cf, headRev+":"+relPath, gate.HeadOid)
		if err != nil {
			return DiffContent{}, fmt.Errorf("codeworkspace: read diff HEAD side: %w", err)
		}
	}

	return DiffContent{
		Path:     relPath,
		Language: languageFor(relPath),
		Head:     head,
		Worktree: DiffSide{Kind: worktree.Kind, Text: worktree.Text, Bytes: worktree.Bytes, LimitBytes: worktree.LimitBytes, Stat: worktree.Stat},
	}, nil
}

// readHeadSide reads relPath at HEAD via the lazily-built catfile.Session, with the worktree side's
// 8 MiB gate, so the sides agree on too large.
func readHeadSide(ctx context.Context, cf *catfile.Session, rev, ifOid string) (DiffSide, error) {
	var info catfile.ObjectInfo
	var data []byte
	var err error
	if ifOid != "" && !strings.Contains(rev, "\n") {
		if known, cerr := cf.Check(ctx, rev); cerr == nil && known.OID == ifOid {
			return DiffSide{Kind: "unchanged", Oid: ifOid, LimitBytes: MaxReadBytes}, nil
		}
	}
	if strings.Contains(rev, "\n") {
		// gitsession.Blob's guard: a newline in the request desynchronises the batch protocol for
		// the session's life, so such a path takes the one-shot path.
		info, data, err = cf.ReadOneShot(ctx, rev)
	} else {
		info, data, err = cf.Read(ctx, rev)
	}

	switch {
	case errors.Is(err, catfile.ErrMissing):
		return DiffSide{Kind: "missing", LimitBytes: MaxReadBytes}, nil
	case errors.Is(err, catfile.ErrTooLarge):
		return DiffSide{Kind: "tooLarge", LimitBytes: MaxReadBytes}, nil
	case err != nil:
		return DiffSide{}, err
	}

	sniffLen := len(data)
	if sniffLen > binarySniffBytes {
		sniffLen = binarySniffBytes
	}
	if strings.IndexByte(string(data[:sniffLen]), 0) >= 0 {
		return DiffSide{Kind: "binary", Bytes: int(info.Size), LimitBytes: MaxReadBytes, Oid: info.OID}, nil
	}

	return DiffSide{Kind: "found", Text: string(data), Bytes: int(info.Size), LimitBytes: MaxReadBytes, Oid: info.OID}, nil
}
