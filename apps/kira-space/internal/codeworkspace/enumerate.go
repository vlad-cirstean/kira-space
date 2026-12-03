package codeworkspace

import (
	"context"
	"fmt"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
)

// EnumerateAll lists every tracked and untracked-not-ignored file in root, unfiltered: the project tree must show README.md and Taskfile.yml beside parseable sources.
// ListFiles (files.go) and Search (search.go) are its only callers.
func EnumerateAll(ctx context.Context, runner gitclient.Runner, gitPath, root string) ([]string, error) {
	args := []string{"ls-files", "-z", "--cached", "--others", "--exclude-standard"}
	res, err := gitclient.Run(ctx, runner, gitPath, gitclient.Spec{Dir: root, Args: args, ReadOnly: true})
	if cerr := gitclient.Classify(ctx, args, res, err); cerr != nil {
		return nil, fmt.Errorf("codeworkspace: git ls-files: %w", cerr)
	}

	out := strings.TrimRight(string(res.Stdout), "\x00")
	if out == "" {
		return nil, nil
	}
	split := strings.Split(out, "\x00")
	// An unmerged path lists once per index stage; stages are adjacent.
	paths := split[:1]
	for _, p := range split[1:] {
		if p != paths[len(paths)-1] {
			paths = append(paths, p)
		}
	}
	return paths, nil
}
