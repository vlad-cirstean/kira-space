package model

import (
	"fmt"

	"github.com/kirathecat/kira-studio/internal/palette"
)

// CodeRepo is one `code_repos` row: a repository imported into the code workspace, not a
// `connections` row.
type CodeRepo struct {
	ID        string `json:"id"`
	Name      string `json:"name"`
	Root      string `json:"root"`
	RepoID    string `json:"repoId"`
	SortOrder int    `json:"sortOrder"`
	Color     string `json:"color"`
	CreatedAt string `json:"createdAt"`
	Hidden    bool   `json:"hidden"`
	// HiddenRev counts writes of Hidden; storage-only.
	HiddenRev int `json:"-"`
}

// Validate asserts the identity fields no SQL constraint covers, the same discipline
// TabRecord.Validate already follows.
func (r CodeRepo) Validate() error {
	if r.ID == "" {
		return fmt.Errorf("model: code repo: id is required")
	}
	if r.Name == "" {
		return fmt.Errorf("model: code repo %q: name is required", r.ID)
	}
	if r.Root == "" {
		return fmt.Errorf("model: code repo %q: root is required", r.ID)
	}
	if r.RepoID == "" {
		return fmt.Errorf("model: code repo %q: repoId is required", r.ID)
	}
	if !palette.Valid(r.Color) {
		return fmt.Errorf("model: code repo %q: invalid colour %q", r.ID, r.Color)
	}
	return nil
}
