package codeworkspace

import (
	"errors"
	"fmt"
	"io/fs"

	"github.com/kirathecat/kira-studio/internal/fileservice"
)

// The task Files window lists what is on disk: one readdir per opened folder. Git is never asked;
// `.git` lists like any folder. Find and content search live in internal/filesearch.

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

// ListDir lists dir ("" is the root) sorted by name; a folder that vanished lists empty.
func ListDir(files *fileservice.Service, dir string) (DirListing, error) {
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
		if len(out.Entries) == MaxListedFiles {
			out.Truncated = true
			break
		}
		out.Entries = append(out.Entries, FileEntry{Name: e.Name, Dir: e.Dir})
	}
	return out, nil
}
