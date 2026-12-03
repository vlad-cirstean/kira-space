package codeworkspace

import (
	"context"
	"errors"
	"fmt"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/catfile"
)

// DiffSide is one side of a HEAD-vs-worktree diff, with the same four-value classification FileContent gives the worktree side.
type DiffSide struct {
	Kind       string `json:"kind"` // found | binary | tooLarge | missing | unchanged
	Text       string `json:"text"`
	Bytes      int    `json:"bytes"`
	LimitBytes int    `json:"limitBytes"`
	// Stat identifies the worktree side; Oid identifies the HEAD side's blob. A caller passes them
	// back as DiffGate to skip re-reading a side that has not changed.
	Stat *FileStat `json:"stat,omitempty"`
	Oid  string    `json:"oid,omitempty"`
}

// DiffGate carries what a caller already holds. A side that still matches answers kind
// "unchanged" with no text.
type DiffGate struct {
	WorktreeStat *FileStat
	HeadOid      string
}

// DiffContent is ReadDiff's wire shape. It has no status field: the two sides say it (HEAD missing is added, worktree missing is deleted, both present is modified).
type DiffContent struct {
	Path     string   `json:"path"`
	Language string   `json:"language"`
	Head     DiffSide `json:"head"`
	Worktree DiffSide `json:"worktree"`
	// ContentHash identifies Worktree; set only by the uncommitted review read, which echoes it on
	// a mark or comment so the server can refuse one built on content the user never saw.
	ContentHash string `json:"contentHash,omitempty"`
}

// ReadDiff reads relPath's HEAD and worktree content for a diff tab, validating relPath against the session root like every other read primitive.
func ReadDiff(ctx context.Context, s *Session, relPath string) (DiffContent, error) {
	return ReadDiffGated(ctx, s, relPath, DiffGate{})
}

// ReadDiffGated is ReadDiff that skips a side gate still matches.
func ReadDiffGated(ctx context.Context, s *Session, relPath string, gate DiffGate) (DiffContent, error) {
	cf, err := s.catfileSession()
	if err != nil {
		return DiffContent{}, fmt.Errorf("codeworkspace: read diff HEAD side: %w", err)
	}
	return readDiffAt(ctx, cf, s.Root, "HEAD", relPath, gate)
}

// ReadDiffAt is ReadDiff over an explicit root and revision: relPath at headRev (a commit-ish; "" means no original) against the file under root.
// A linked worktree passes its own tip, since "HEAD" through a shared cat-file session resolves the main checkout's HEAD.
func ReadDiffAt(ctx context.Context, cf *catfile.Session, root, headRev, relPath string) (DiffContent, error) {
	return readDiffAt(ctx, cf, root, headRev, relPath, DiffGate{})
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

// readHeadSide reads relPath at HEAD via the session's lazily-built catfile.Session, with the worktree side's 8 MiB gate (MaxReadBytes), not catfile's larger
// default, so the two sides never disagree on what is too large.
func readHeadSide(ctx context.Context, cf *catfile.Session, rev, ifOid string) (DiffSide, error) {
	var info catfile.ObjectInfo
	var data []byte
	var err error
	// --batch-check reads no content; a matching blob id means the caller's copy is current.
	if ifOid != "" && !strings.Contains(rev, "\n") {
		if known, cerr := cf.Check(ctx, rev); cerr == nil && known.OID == ifOid {
			return DiffSide{Kind: "unchanged", Oid: ifOid, LimitBytes: MaxReadBytes}, nil
		}
	}
	if strings.Contains(rev, "\n") {
		// gitsession.Blob's guard, carried verbatim: a newline in the request desynchronises the one-line-in/one-line-out batch protocol for the session's life,
		// so such a path goes through the one-shot argv-only path.
		info, data, err = cf.ReadOneShot(ctx, rev)
	} else {
		info, data, err = cf.Read(ctx, rev)
	}

	switch {
	case errors.Is(err, catfile.ErrMissing):
		// A new file, an untracked file or an unborn HEAD: all "no original" for the diff.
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
