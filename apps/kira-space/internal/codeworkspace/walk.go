package codeworkspace

import (
	"context"

	"github.com/kirathecat/kira-studio/internal/fileservice"
)

// walkTree calls fn for every file and folder under the worktree root, in walk order, reading disk
// only. `.git` (folder, or file in a linked worktree) is the one skip; a symlink is one entry and
// is never entered. fn may return fs.SkipAll; a cancelled ctx ends the walk with its error.
func walkTree(ctx context.Context, files *fileservice.Service, fn func(rel string, dir bool) error) error {
	opts := fileservice.WalkOptions{SkipDir: InGitDir, SkipUnreadable: true}
	return files.Walk(".", opts, func(e fileservice.Entry) error {
		if err := ctx.Err(); err != nil {
			return err
		}
		if InGitDir(e.Name) {
			return nil
		}
		return fn(e.Name, e.Dir)
	})
}
