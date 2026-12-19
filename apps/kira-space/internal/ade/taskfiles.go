package ade

import (
	"context"
	"errors"
	"fmt"
	"io/fs"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/codeworkspace"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/filesearch"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/fileservice"
)

// taskWorktree loads a task branch, its repo entry and worktree path ("" when none) from the branch
// row; gate runs before the repo opens.
func (b *TaskBoard) taskWorktree(ctx context.Context, branchID string, gate func(tc *taskCtx, sb model.AdeTaskBranch) error) (*gitsession.RepoEntry, model.AdeTaskBranch, string, error) {
	sb, err := b.deps.Tasks.GetBranch(branchID)
	if err != nil {
		return nil, sb, "", err
	}
	tc, err := b.loadTaskCtx(sb.TaskID)
	if err != nil {
		return nil, sb, "", err
	}
	if gate != nil {
		if err := gate(tc, sb); err != nil {
			return nil, sb, "", err
		}
	}
	entry, err := b.openRepo(ctx, sb.CodeRepoID)
	if err != nil {
		return nil, sb, "", err
	}
	worktree, err := b.worktreeOf(ctx, sb)
	return entry, sb, worktree, err
}

// ErrNoMainWorktree marks a file call on a row without a worktree whose repo's main worktree is
// missing; maps to E_NOT_FOUND.
var ErrNoMainWorktree = errors.New("ade: the repository's main worktree is missing")

// ErrBadPath marks a path outside the task worktree; maps to E_BAD_REQUEST.
var ErrBadPath = errors.New("ade: path is outside the worktree")

// ErrTargetMissing marks a reveal or open target gone from the worktree; maps to E_NOT_FOUND.
var ErrTargetMissing = errors.New("ade: the file no longer exists in the worktree")

// mainWorktree is the repo's main worktree: Summary.Root when imported at it, else git's first
// record; a bare or missing checkout is ErrNoMainWorktree.
func mainWorktree(ctx context.Context, entry *gitsession.RepoEntry) (string, error) {
	root := ""
	if !entry.Summary.IsBare && !entry.Summary.IsLinkedWorktree {
		root = entry.Summary.Root
	} else {
		list, err := entry.Worktrees(ctx)
		if err != nil {
			return "", err
		}
		for _, w := range list {
			if w.IsMain && !w.IsBare {
				root = w.Path
			}
		}
	}
	if root == "" {
		return "", ErrNoMainWorktree
	}
	info, err := fileservice.Host().Lstat(root)
	if err != nil || !info.Dir {
		return "", ErrNoMainWorktree
	}
	return root, nil
}

// taskSession opens or reuses the branch worktree's file session; a row without one uses its repo's
// main worktree and main is true; gate may refuse the task first.
func (b *TaskBoard) taskSession(ctx context.Context, branchID string, gate func(tc *taskCtx, sb model.AdeTaskBranch) error) (sess *codeworkspace.Session, main bool, err error) {
	entry, sb, worktree, err := b.taskWorktree(ctx, branchID, gate)
	if err != nil {
		return nil, false, err
	}
	if worktree == "" {
		main = true
		if worktree, err = mainWorktree(ctx, entry); err != nil {
			return nil, false, err
		}
	}
	return b.taskFiles.Open(sb.ID, worktree, entry.Repo.Runner(), entry.Repo.GitPath()), main, nil
}

// badPath maps a path escape to ErrBadPath; callers map fs.ErrNotExist first.
func badPath(err error) error {
	if errors.Is(err, fileservice.ErrEscapes) || errors.Is(err, fileservice.ErrInvalidPath) {
		return fmt.Errorf("%w: %v", ErrBadPath, err)
	}
	return err
}

// TaskFileDir is one folder of the worktree plus its root; Main is true when the row has no
// worktree, so the root is the repo's main.
type TaskFileDir struct {
	codeworkspace.DirListing
	Root string
	Main bool
}

// TaskFiles lists one folder of the task worktree ("" is the root) from disk.
func (b *TaskBoard) TaskFiles(ctx context.Context, branchID, dir string) (TaskFileDir, error) {
	sess, main, err := b.taskSession(ctx, branchID, nil)
	if err != nil {
		return TaskFileDir{}, err
	}
	files, err := sess.Files()
	if err != nil {
		return TaskFileDir{}, err
	}
	l, err := codeworkspace.ListDir(files, dir)
	if err != nil {
		return TaskFileDir{}, badPath(err)
	}
	return TaskFileDir{DirListing: l, Root: sess.Root, Main: main}, nil
}

// TaskFilesStatus is the worktree's git status glyphs by path: the one call here that asks git.
func (b *TaskBoard) TaskFilesStatus(ctx context.Context, branchID string) (map[string]string, error) {
	sess, _, err := b.taskSession(ctx, branchID, nil)
	if err != nil {
		return nil, err
	}
	return codeworkspace.Status(ctx, sess)
}

// TaskFilesFind lists the worktree paths whose name holds query; a newer find cancels this one.
func (b *TaskBoard) TaskFilesFind(ctx context.Context, branchID, query string) (filesearch.FoundPaths, error) {
	sess, _, err := b.taskSession(ctx, branchID, nil)
	if err != nil {
		return filesearch.FoundPaths{}, err
	}
	files, err := sess.Files()
	if err != nil {
		return filesearch.FoundPaths{}, err
	}
	return filesearch.Find(sess.BeginFind(ctx), files, query)
}

func (b *TaskBoard) TaskFileRead(ctx context.Context, branchID, rel string, ifStat *codeworkspace.FileStat) (codeworkspace.FileContent, error) {
	sess, _, err := b.taskSession(ctx, branchID, nil)
	if err != nil {
		return codeworkspace.FileContent{}, err
	}
	files, err := sess.Files()
	if err != nil {
		return codeworkspace.FileContent{}, err
	}
	if _, err := files.Path(rel); err != nil {
		return codeworkspace.FileContent{}, badPath(err)
	}
	return codeworkspace.ReadFileIf(files, rel, ifStat)
}

// TaskFileWrite saves text over a worktree file when its hash equals baseHash ("" means absent),
// returning the new hash. The root is the one TaskFileRead uses, so the task folder is unreachable;
// a host task's worktree is not on this machine and is refused.
func (b *TaskBoard) TaskFileWrite(ctx context.Context, branchID, rel, text, baseHash string) (string, error) {
	sess, _, err := b.taskSession(ctx, branchID, func(tc *taskCtx, _ model.AdeTaskBranch) error {
		if tc.task.HostID != "" {
			return notOnHost("Editing worktree files")
		}
		return nil
	})
	if err != nil {
		return "", err
	}
	files, err := sess.Files()
	if err != nil {
		return "", err
	}
	// Before Path: under a pointer-file .git the path does not resolve, and "not a directory" is
	// no answer.
	if codeworkspace.GitPointer(files, rel) {
		return "", codeworkspace.ErrGitFile
	}
	if _, err := files.Path(rel); err != nil {
		return "", badPath(err)
	}
	return codeworkspace.WriteFile(files, rel, text, baseHash)
}

// TaskFileBlame blames one 1-based line of a worktree file, in the branch's worktree else the main
// one; uncommitted lines answer the all-zero sha.
func (b *TaskBoard) TaskFileBlame(ctx context.Context, branchID, rel string, line int) (porcelain.BlameLine, error) {
	entry, _, root, err := b.taskWorktree(ctx, branchID, nil)
	if err != nil {
		return porcelain.BlameLine{}, err
	}
	if root == "" {
		if root, err = mainWorktree(ctx, entry); err != nil {
			return porcelain.BlameLine{}, err
		}
	}
	files, err := codeworkspace.Files(root)
	if err != nil {
		return porcelain.BlameLine{}, err
	}
	if _, err := files.Path(rel); err != nil {
		return porcelain.BlameLine{}, badPath(err)
	}
	return entry.BlameLineIn(ctx, root, rel, line)
}

// TaskFileGoToTarget resolves a review path against the branch's worktree else the repo's main
// worktree: live with that worktree's drift hunks, historical at rev, or unavailable.
func (b *TaskBoard) TaskFileGoToTarget(ctx context.Context, branchID, rev, rel string) (gitsession.GoToTarget, error) {
	entry, _, root, err := b.taskWorktree(ctx, branchID, nil)
	if err != nil {
		return gitsession.GoToTarget{}, err
	}
	if root == "" {
		if root, err = mainWorktree(ctx, entry); err != nil {
			return gitsession.GoToTarget{}, err
		}
	}
	files, err := codeworkspace.Files(root)
	if err != nil {
		return gitsession.GoToTarget{}, err
	}
	if _, err := files.Path(rel); err != nil {
		return gitsession.GoToTarget{}, badPath(err)
	}
	t, err := entry.GoToTargetIn(ctx, root, rev, rel)
	if errors.Is(err, gitsession.ErrPathEscapesRoot) {
		return t, fmt.Errorf("%w: %v", ErrBadPath, err)
	}
	return t, err
}

func (b *TaskBoard) TaskFilesSession(ctx context.Context, branchID string) (*codeworkspace.Session, error) {
	sess, _, err := b.taskSession(ctx, branchID, nil)
	return sess, err
}

func (b *TaskBoard) TaskFilesPeek(branchID string) *codeworkspace.Session {
	return b.taskFiles.Peek(branchID)
}

func (b *TaskBoard) TaskFilesClose(branchID string) { b.taskFiles.Close(branchID) }

func (b *TaskBoard) TaskFileTarget(ctx context.Context, branchID, rel string) (root, abs string, err error) {
	sess, _, err := b.taskSession(ctx, branchID, nil)
	if err != nil {
		return "", "", err
	}
	if rel == "" {
		return sess.Root, sess.Root, nil
	}
	files, err := sess.Files()
	if err != nil {
		return "", "", err
	}
	abs, err = files.Path(rel)
	if err != nil {
		return "", "", badPath(err)
	}
	if _, err := files.Stat(rel); err != nil {
		if errors.Is(err, fs.ErrNotExist) {
			return "", "", ErrTargetMissing
		}
		return "", "", err
	}
	return sess.Root, abs, nil
}
