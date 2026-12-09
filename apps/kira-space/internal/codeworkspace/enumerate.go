package codeworkspace

import (
	"context"
	"fmt"
	"path"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
)

// EnumerateAll lists every tracked and untracked-not-ignored file in root, unfiltered, so the tree
// shows README.md and Taskfile.yml, then the gitignored env files (isEnvFile). Only ListFiles and
// Search call it.
func EnumerateAll(ctx context.Context, runner gitclient.Runner, gitPath, root string) ([]string, error) {
	args := []string{"ls-files", "-z", "--cached", "--others", "--exclude-standard"}
	res, err := gitclient.Run(ctx, runner, gitPath, gitclient.Spec{Dir: root, Args: args, ReadOnly: true})
	if cerr := gitclient.Classify(ctx, args, res, err); cerr != nil {
		return nil, fmt.Errorf("codeworkspace: git ls-files: %w", cerr)
	}

	paths := splitNul(res.Stdout)
	// An unmerged path lists once per index stage; stages are adjacent.
	if len(paths) > 1 {
		dedup := paths[:1]
		for _, p := range paths[1:] {
			if p != dedup[len(dedup)-1] {
				dedup = append(dedup, p)
			}
		}
		paths = dedup
	}

	// Ignored env files hold local config the owner edits; --directory keeps ignored trees
	// (node_modules/, dist/) collapsed to one entry so the walk stays cheap.
	ignoredArgs := []string{"ls-files", "-z", "--others", "--ignored", "--exclude-standard", "--directory"}
	ires, err := gitclient.Run(ctx, runner, gitPath, gitclient.Spec{Dir: root, Args: ignoredArgs, ReadOnly: true})
	if cerr := gitclient.Classify(ctx, ignoredArgs, ires, err); cerr != nil {
		return nil, fmt.Errorf("codeworkspace: git ls-files: %w", cerr)
	}
	for _, p := range splitNul(ires.Stdout) {
		if !strings.HasSuffix(p, "/") && !InGitDir(p) && isEnvFile(path.Base(p)) {
			paths = append(paths, p)
		}
	}
	return paths, nil
}

func splitNul(b []byte) []string {
	out := strings.TrimRight(string(b), "\x00")
	if out == "" {
		return nil
	}
	return strings.Split(out, "\x00")
}

// isEnvFile says base is a dotenv-style file: .env, .env.*, *.env or .envrc.
func isEnvFile(base string) bool {
	return base == ".env" || base == ".envrc" || strings.HasPrefix(base, ".env.") || strings.HasSuffix(base, ".env")
}
