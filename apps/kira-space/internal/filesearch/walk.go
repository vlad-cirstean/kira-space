package filesearch

import (
	"context"

	"github.com/kirathecat/kira-studio/internal/fileservice"
)

// walkTree calls fn for every file and folder under the worktree root, in walk order, reading disk
// only, `.git` included. A symlink is one entry and is never entered; an unreadable subfolder is
// skipped. fn may return fs.SkipAll; a cancelled ctx ends the walk with its error.
func walkTree(ctx context.Context, files *fileservice.Service, fn func(rel string, dir bool) error) error {
	opts := fileservice.WalkOptions{SkipUnreadable: true}
	return files.Walk(".", opts, func(e fileservice.Entry) error {
		if err := ctx.Err(); err != nil {
			return err
		}
		return fn(e.Name, e.Dir)
	})
}
