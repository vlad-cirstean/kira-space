package codeworkspace

import (
	"context"
	"errors"
	"fmt"
	"io/fs"
	"path"
	"strings"

	"golang.org/x/text/unicode/norm"

	"github.com/kirathecat/kira-studio/internal/fileservice"
)

// The task Files window lists what is on disk: one readdir per opened folder, a walk for the name
// find. Git is never asked; `.git` is the only entry skipped.

// FileEntry is one folder entry. A symlink is a file entry: it is never expanded.
type FileEntry struct {
	Name string `json:"name"`
	Dir  bool   `json:"dir"`
}

// DirListing is one folder; Truncated says it held more than MaxListedFiles entries.
type DirListing struct {
	Entries   []FileEntry `json:"entries"`
	Truncated bool        `json:"truncated"`
}

// ListDir lists dir ("" is the root) sorted by name. A `.git` path is refused as an invalid path,
// a folder that vanished lists empty.
func ListDir(files *fileservice.Service, dir string) (DirListing, error) {
	if InGitDir(dir) {
		return DirListing{}, fmt.Errorf("%w: %s is inside .git", fileservice.ErrInvalidPath, dir)
	}
	name := dir
	if name == "" {
		name = "."
	}
	ents, err := files.ReadDir(name)
	if errors.Is(err, fs.ErrNotExist) && dir != "" {
		return DirListing{}, nil
	}
	if err != nil {
		return DirListing{}, fmt.Errorf("codeworkspace: list %q: %w", dir, err)
	}
	out := DirListing{Entries: make([]FileEntry, 0, len(ents))}
	for _, e := range ents {
		if InGitDir(e.Name) {
			continue
		}
		if len(out.Entries) == MaxListedFiles {
			out.Truncated = true
			break
		}
		out.Entries = append(out.Entries, FileEntry{Name: e.Name, Dir: e.Dir})
	}
	return out, nil
}

// FoundPath is one find hit: a worktree-relative path.
type FoundPath struct {
	Path string `json:"path"`
	Dir  bool   `json:"dir"`
}

// FoundPaths is a find answer; Truncated says more than MaxListedFiles paths matched.
type FoundPaths struct {
	Paths     []FoundPath `json:"paths"`
	Truncated bool        `json:"truncated"`
}

func foldName(s string) string { return strings.ToLower(norm.NFC.String(s)) }

// Find lists every file and folder whose base name contains query, case-insensitively.
func Find(ctx context.Context, files *fileservice.Service, query string) (FoundPaths, error) {
	q := foldName(query)
	var out FoundPaths
	err := walkTree(ctx, files, func(rel string, dir bool) error {
		if !strings.Contains(foldName(path.Base(rel)), q) {
			return nil
		}
		if len(out.Paths) == MaxListedFiles {
			out.Truncated = true
			return fs.SkipAll
		}
		out.Paths = append(out.Paths, FoundPath{Path: rel, Dir: dir})
		return nil
	})
	if err != nil {
		return FoundPaths{}, fmt.Errorf("codeworkspace: find: %w", err)
	}
	return out, nil
}
