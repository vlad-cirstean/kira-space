package gitsession

import (
	"context"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
)

// GitRunKind says how RunGit spawns a command.
type GitRunKind int

const (
	// GitRunRead runs a read with --no-optional-locks, outside the write gate.
	GitRunRead GitRunKind = iota
	// GitRunWrite runs through the repo's exclusive write gate and drops the entry's caches after.
	GitRunWrite
	// GitRunRemote runs a fetch or push on its own session without the write gate: it touches no worktree file.
	GitRunRemote
)

// GitStdoutTail is how much stdout RunGit keeps: the last 2 MiB, like every other exec path, so `git log -p`
// in a large repository never sits whole in memory.
const GitStdoutTail = 2 << 20

// RunGit runs one git command an agent asked for in dir and returns its result with stdout capped to the last
// GitStdoutTail bytes (Result.StdoutTruncated); a non-zero exit is not an error. args is the verb and its arguments, without -C.
func (e *RepoEntry) RunGit(ctx context.Context, dir string, args, env []string, kind GitRunKind) (gitclient.Result, error) {
	spec := gitclient.Spec{Dir: dir, Args: args, Env: env, StdoutTail: GitStdoutTail}
	run := func(ctx context.Context) (gitclient.Result, error) {
		return gitclient.Run(ctx, e.Repo.Runner(), e.Repo.GitPath(), spec)
	}
	switch kind {
	case GitRunRead:
		spec.ReadOnly = true
		return run(ctx)
	case GitRunRemote:
		spec.Setsid = true
		defer e.invalidateAfterWrite()
		return run(ctx)
	}
	spec.Setsid = true
	var res gitclient.Result
	defer e.invalidateAfterWrite()
	err := e.Repo.Write(ctx, func(ctx context.Context) error {
		var rerr error
		res, rerr = run(ctx)
		return rerr
	})
	return res, err
}
