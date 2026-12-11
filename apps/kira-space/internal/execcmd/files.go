package execcmd

import (
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"fmt"
	"path/filepath"

	"github.com/kirathecat/kira-studio/internal/fileservice"
)

// maxPinnedFile bounds a file whose content is pinned at render.
const maxPinnedFile = 16 << 20

// FileArg is a worktree path the spawned CLI opens itself. Kira resolves it at render; the agent
// can swap a link in while the approval card waits, so VerifyFiles checks it again at spawn.
type FileArg struct {
	What  string
	Given string // the path as the agent wrote it, which the CLI opens
	Abs   string // symlink-resolved at render
	Sum   string // sha256 of a regular file's content at render, "" for a directory
}

// pinned wraps a renderer so every worktree path it accepts lands in Result.Files.
func pinned(f func([]string, RenderCtx) (Result, error)) func([]string, RenderCtx) (Result, error) {
	return func(argv []string, rc RenderCtx) (Result, error) {
		var pins []FileArg
		rc.pins = &pins
		res, err := f(argv, rc)
		res.Files = pins
		return res, err
	}
}

func pinFile(r Renderer, rc RenderCtx, what, given, abs string) error {
	if rc.pins == nil {
		return nil
	}
	f := FileArg{What: what, Given: given, Abs: abs}
	root, err := fileservice.Host().Resolve(rc.Worktree)
	if err != nil {
		return r.deny("%s %q: worktree unreadable", what, given)
	}
	sum, err := sumFile(root, abs)
	if err != nil {
		return r.deny("%s %q: %v", what, given, err)
	}
	f.Sum = sum
	*rc.pins = append(*rc.pins, f)
	return nil
}

// sumFile returns the content hash of the regular file at abs, "" for a directory. It reads rooted
// at root and refuses symlinks, so it only ever sees the path as pinned.
func sumFile(root, abs string) (string, error) {
	rel, err := filepath.Rel(root, abs)
	if err != nil {
		return "", fmt.Errorf("path is outside the worktree")
	}
	fs, err := fileservice.New(fileservice.Policy{Root: root, Symlinks: fileservice.Refuse, Existing: true})
	if err != nil {
		return "", fmt.Errorf("worktree unreadable")
	}
	rel = filepath.ToSlash(rel)
	st, err := fs.Stat(rel)
	if err != nil {
		// A missing path is the CLI's own error to report; a symlink or special file is not.
		if errors.Is(err, fileservice.ErrNotExist) {
			return "", nil
		}
		return "", fmt.Errorf("not a plain file or directory in the worktree: %v", err)
	}
	if st.Dir {
		return "", nil
	}
	if st.Size > maxPinnedFile {
		return "", fmt.Errorf("file is over %d MiB", maxPinnedFile>>20)
	}
	b, err := fs.ReadFile(rel)
	if err != nil {
		return "", fmt.Errorf("unreadable: %v", err)
	}
	h := sha256.Sum256(b)
	return hex.EncodeToString(h[:]), nil
}

// VerifyFiles refuses a spawn when a pinned path now resolves elsewhere, passes through a
// symlink, or holds other content than the card showed. Call it right before exec.
func VerifyFiles(worktree string, files []FileArg) error {
	if len(files) == 0 {
		return nil
	}
	root, err := fileservice.Host().Resolve(worktree)
	if err != nil {
		return fmt.Errorf("worktree unreadable")
	}
	for _, f := range files {
		abs, err := InsideWorktree(worktree, f.Given)
		if err != nil || abs != f.Abs {
			return fmt.Errorf("%s %q changed after it was checked (it now points elsewhere). Nothing ran", f.What, f.Given)
		}
		if sum, err := sumFile(root, abs); err != nil || sum != f.Sum {
			return fmt.Errorf("%s %q changed after it was checked. Nothing ran", f.What, f.Given)
		}
	}
	return nil
}
