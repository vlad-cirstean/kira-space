package filesearch

import (
	"context"
	"fmt"
	"io/fs"
	"path"
	"strings"

	"golang.org/x/text/unicode/norm"

	"github.com/kirathecat/kira-studio/internal/fileservice"
)

// MaxFound caps one find answer, an IPC payload limit.
const MaxFound = 200_000

// FoundPath is one find hit: a root-relative path.
type FoundPath struct {
	Path string `json:"path"`
	Dir  bool   `json:"dir"`
}

// FoundPaths is a find answer; Truncated says more than MaxFound paths matched.
type FoundPaths struct {
	Paths     []FoundPath `json:"paths"`
	Truncated bool        `json:"truncated"`
}

func foldName(s string) string { return strings.ToLower(norm.NFC.String(s)) }

// Find lists every file and folder whose base name contains query, case-insensitively and NFC
// folded, in walk order.
func Find(ctx context.Context, files *fileservice.Service, query string) (FoundPaths, error) {
	q := foldName(query)
	var out FoundPaths
	err := walkTree(ctx, files, func(rel string, dir bool) error {
		if !strings.Contains(foldName(path.Base(rel)), q) {
			return nil
		}
		if len(out.Paths) == MaxFound {
			out.Truncated = true
			return fs.SkipAll
		}
		out.Paths = append(out.Paths, FoundPath{Path: rel, Dir: dir})
		return nil
	})
	if err != nil {
		return FoundPaths{}, fmt.Errorf("filesearch: find: %w", err)
	}
	return out, nil
}
