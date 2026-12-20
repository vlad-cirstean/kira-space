package gitsession

import (
	"context"
	"fmt"
	"path/filepath"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitops"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitpreflight"
	"github.com/kirathecat/kira-studio/internal/fileservice"
)

// worktreeGitDir reads a worktree's git dir from its `.git` entry without a spawn: a directory is
// itself, a file holds `gitdir: <path>`.
func worktreeGitDir(path string) string {
	dot := filepath.Join(path, ".git")
	info, err := fileservice.Host().Stat(dot)
	if err != nil {
		return ""
	}
	if info.Dir {
		return dot
	}
	raw, _, err := fileservice.Host().Read(dot, 0)
	if err != nil {
		return ""
	}
	dir, ok := strings.CutPrefix(strings.TrimSpace(string(raw)), "gitdir:")
	if !ok {
		return ""
	}
	dir = strings.TrimSpace(dir)
	if !filepath.IsAbs(dir) {
		dir = filepath.Join(path, dir)
	}
	return dir
}

// WorktreeInProgress classifies the half-done operation (rebase, merge, cherry-pick...) in the
// worktree at path; nil when none.
func (e *RepoEntry) WorktreeInProgress(path string, status []porcelain.StatusEntry) *gitpreflight.InProgressOperation {
	gitDir := worktreeGitDir(path)
	if gitDir == "" {
		return nil
	}
	files := gitops.ReadInProgressStateFiles(gitDir)
	return gitpreflight.ClassifyInProgress(files, gitpreflight.UnmergedPaths(porcelain.StatusResult{Entries: status}))
}

// WorktreeAbort aborts the operation in progress at path; errors when none or git has no abort.
func (e *RepoEntry) WorktreeAbort(ctx context.Context, path string) error {
	status, err := e.WorktreeStatus(ctx, path)
	if err != nil {
		return err
	}
	op := e.WorktreeInProgress(path, status)
	if op == nil {
		return fmt.Errorf("no operation is in progress in %s", path)
	}
	args, ok := gitops.AbortArgs(op.Kind)
	if !ok {
		return fmt.Errorf("git cannot abort a %s", op.Kind)
	}
	return e.Repo.Write(ctx, func(ctx context.Context) error {
		res, rerr := gitclient.Run(ctx, e.Repo.Runner(), e.Repo.GitPath(), gitclient.Spec{
			Dir: path, Args: args, ReadOnly: false, Setsid: true,
		})
		if ctx.Err() != nil || rerr != nil {
			return gitclient.Classify(ctx, args, res, rerr)
		}
		if res.ExitCode != 0 {
			_, msg := gitops.ClassifyOpError(string(res.Stderr), res.ExitCode)
			return fmt.Errorf("git %s: %s", strings.Join(args, " "), msg)
		}
		return nil
	})
}

// FastForwardWorktree runs `git merge --ff-only` to target in the worktree at dir; git's message is
// the error.
func (e *RepoEntry) FastForwardWorktree(ctx context.Context, dir, target string) error {
	defer e.invalidateAfterWrite()
	return e.writeIn(ctx, dir, gitops.MergeFFOnlyArgs(target))
}

// DetachWorktree detaches (`git switch --detach`) at the same commit; files and local changes stay.
func (e *RepoEntry) DetachWorktree(ctx context.Context, dir string) error {
	defer e.invalidateAfterWrite()
	return e.writeIn(ctx, dir, gitops.DetachHeadArgs())
}

// SwitchWorktree runs `git switch --no-guess` for branch at dir; git refuses when held elsewhere or
// changes would be overwritten.
func (e *RepoEntry) SwitchWorktree(ctx context.Context, dir, branch string) error {
	defer e.invalidateAfterWrite()
	return e.writeIn(ctx, dir, gitops.SwitchArgs(branch, false))
}

// SwitchWorktreeTracking makes branch at dir from the remote ref remoteRef, tracking it.
func (e *RepoEntry) SwitchWorktreeTracking(ctx context.Context, dir, branch, remoteRef string) error {
	defer e.invalidateAfterWrite()
	return e.writeIn(ctx, dir, gitops.SwitchTrackArgs(branch, remoteRef))
}

// FastForwardRef moves an unchecked-out branch from oldSha to newSha; fails if the ref no longer
// holds oldSha.
func (e *RepoEntry) FastForwardRef(ctx context.Context, ref, newSha, oldSha string) error {
	defer e.invalidateAfterWrite()
	return e.writeIn(ctx, repoWorkingDir(e.Summary), gitops.FastForwardRefArgs(ref, newSha, oldSha))
}

// writeIn runs one write spawn in dir through the write gate.
func (e *RepoEntry) writeIn(ctx context.Context, dir string, args []string) error {
	return e.Repo.Write(ctx, func(ctx context.Context) error {
		res, rerr := gitclient.Run(ctx, e.Repo.Runner(), e.Repo.GitPath(), gitclient.Spec{
			Dir: dir, Args: args, ReadOnly: false, Setsid: true,
		})
		if ctx.Err() != nil || rerr != nil {
			return gitclient.Classify(ctx, args, res, rerr)
		}
		if res.ExitCode != 0 {
			_, msg := gitops.ClassifyOpError(string(res.Stderr), res.ExitCode)
			return fmt.Errorf("git %s: %s", strings.Join(args, " "), msg)
		}
		return nil
	})
}

// runInDirAllowing runs a read-only spawn in dir, tolerating some exit codes.
func (e *RepoEntry) runInDirAllowing(ctx context.Context, dir string, args []string, ok ...int) (gitclient.Result, error) {
	var res gitclient.Result
	err := e.Repo.Read(ctx, func(ctx context.Context) error {
		r, rerr := gitclient.Run(ctx, e.Repo.Runner(), e.Repo.GitPath(), gitclient.Spec{Dir: dir, Args: args, ReadOnly: true, OKExits: ok})
		res = r
		if rerr != nil {
			return gitclient.Classify(ctx, args, r, rerr)
		}
		for _, code := range ok {
			if r.ExitCode == code {
				return nil
			}
		}
		return gitclient.Classify(ctx, args, r, nil)
	})
	return res, err
}

// WorktreeHead returns the full ref HEAD points to ("" when detached) and its commit.
func (e *RepoEntry) WorktreeHead(ctx context.Context, path string) (ref, tip string, err error) {
	res, err := e.runInDirAllowing(ctx, path, []string{"symbolic-ref", "-q", "HEAD"}, 0, 1)
	if err != nil {
		return "", "", err
	}
	if res.ExitCode == 0 {
		ref = strings.TrimSpace(string(res.Stdout))
	}
	res, err = e.runInDirAllowing(ctx, path, []string{"rev-parse", "--verify", "-q", "HEAD"}, 0, 1)
	if err != nil {
		return "", "", err
	}
	if res.ExitCode == 0 {
		tip = strings.TrimSpace(string(res.Stdout))
	}
	return ref, tip, nil
}

// WorktreeUpstreamTip returns the upstream commit of the worktree branch, "" when none.
func (e *RepoEntry) WorktreeUpstreamTip(ctx context.Context, path string) (string, error) {
	res, err := e.runInDirAllowing(ctx, path, []string{"rev-parse", "--verify", "-q", "@{upstream}"}, 0, 1, 128)
	if err != nil {
		return "", err
	}
	if res.ExitCode != 0 {
		return "", nil
	}
	return strings.TrimSpace(string(res.Stdout)), nil
}
