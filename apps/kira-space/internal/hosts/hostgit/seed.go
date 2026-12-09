package hostgit

import (
	"context"
	"errors"
	"fmt"
	"io"
	"path"
	"path/filepath"
	"slices"
	"strconv"
	"strings"
	"time"

	"github.com/cenkalti/backoff/v5"

	"github.com/kirathecat/kira-studio/internal/fileservice"
)

// Files writes and removes a file in a host. The bundle fallback needs it; the host task Store's
// file ops satisfy it. Write streams r, which holds exactly size bytes, so a large bundle is never
// held in memory.
type Files interface {
	Write(ctx context.Context, hostID, hostPath string, r io.Reader, size int64) error
	Remove(ctx context.Context, hostID, hostPath string) error
}

// Seeder puts a repository's base branch into a host and creates the task worktree. Every step
// prints a line through Log, so the first run's log shows what ran where: `kira-git seed`.
type Seeder struct {
	Mirrors *Mirrors
	Link    Link
	Files   Files // bundle fallback; nil means a failed pack stream fails the seed
	Log     func(line string)
	// Tries is how many pack stream fetches run before the bundle fallback. Default 3.
	Tries int
	// Interval is the wait between those fetches. Default 500 ms.
	Interval time.Duration
}

// SeedSpec names one seed.
type SeedSpec struct {
	HostID string
	RepoID string
	Source string // the user's clone on this machine; the mirror takes its Base from here
	Base   string // base branch
	Branch string // task branch, created from Base; equal to Base uses Base itself
	// WorkRoot is the host's work volume (/kira/work). Repos live in <WorkRoot>/repos/<RepoID>.git
	// and worktrees in <WorkRoot>/wt/<RepoID>/<Branch>.
	WorkRoot string
	// Runner is the kira-runner path in the host: git's ext:: URL runs its pack-bridge.
	Runner string
	Depth  int // above zero: shallow seed of that many commits
}

// SeedResult says where the work landed.
type SeedResult struct {
	Repo     string // host path of the bare repository
	Worktree string // host path of the task worktree
	Bundle   bool   // the pack stream failed and a bundle carried the history
}

// RepoPath is the host path of repoID's bare repository.
func RepoPath(workRoot, repoID string) string { return path.Join(workRoot, "repos", repoID+".git") }

// WorktreePath is the host path of a task's worktree.
func WorktreePath(workRoot, repoID, branch string) string {
	return path.Join(workRoot, "wt", repoID, branch)
}

func (s *Seeder) say(format string, a ...any) {
	if s.Log != nil {
		s.Log("kira-git seed: " + fmt.Sprintf(format, a...))
	}
}

// Seed runs the three steps: mirror up to date, host repo fetches from the mirror, worktree.
func (s *Seeder) Seed(ctx context.Context, sp SeedSpec) (SeedResult, error) {
	var res SeedResult
	if err := checkSeed(sp); err != nil {
		return res, err
	}
	x := Exec{Link: s.Link, HostID: sp.HostID}
	res.Repo, res.Worktree = RepoPath(sp.WorkRoot, sp.RepoID), WorktreePath(sp.WorkRoot, sp.RepoID, sp.Branch)

	if sp.Base == sp.Branch {
		// The branch is the base: refetching would reset the host's own commits on it, and git
		// refuses to update a checked-out branch.
		if listed, _ := s.listed(ctx, x, res); listed {
			s.say("worktree: %s exists", res.Worktree)
			return res, nil
		}
	}
	s.say("mirror: fetch %s from %s", sp.Base, sp.Source)
	if err := s.Mirrors.Update(ctx, sp.RepoID, sp.Source, sp.Base); err != nil {
		return res, fmt.Errorf("mirror update: %w", err)
	}
	if err := s.Mirrors.CheckBranch(ctx, sp.Branch); err != nil {
		return res, err
	}

	if _, err := x.Run(ctx, sp.WorkRoot, "init", "--bare", "-q", res.Repo); err != nil {
		return res, fmt.Errorf("host repo init: %w", err)
	}
	s.say("host: fetch %s into %s over the mirror's pack stream", sp.Base, res.Repo)
	bundled, err := s.fill(ctx, x, sp, res.Repo)
	if err != nil {
		return res, err
	}
	res.Bundle = bundled
	if tip, terr := x.Run(ctx, res.Repo, "rev-parse", "refs/heads/"+sp.Base); terr == nil {
		s.say("host: %s at %s", sp.Base, strings.TrimSpace(tip)[:min(12, len(strings.TrimSpace(tip)))])
	}

	if err := s.worktree(ctx, x, sp, res); err != nil {
		return res, err
	}
	return res, nil
}

func checkSeed(sp SeedSpec) error {
	if err := checkID("host", sp.HostID); err != nil {
		return err
	}
	if err := checkID("repo", sp.RepoID); err != nil {
		return err
	}
	for name, v := range map[string]string{"work root": sp.WorkRoot, "runner": sp.Runner} {
		if !path.IsAbs(v) || strings.ContainsAny(v, " \t\r\n%") {
			return fmt.Errorf("hostgit: %s %q must be an absolute path without spaces", name, v)
		}
	}
	if sp.Base == "" || sp.Branch == "" || sp.Source == "" || sp.Depth < 0 {
		return errors.New("hostgit: seed needs source, base and branch")
	}
	return nil
}

// fill fetches the base branch into the host repo. The pack stream gets Tries attempts; then the
// bundle fallback runs when Files is set.
func (s *Seeder) fill(ctx context.Context, x Exec, sp SeedSpec, repo string) (bundled bool, err error) {
	tries := s.Tries
	if tries <= 0 {
		tries = 3
	}
	interval := s.Interval
	if interval <= 0 {
		interval = 500 * time.Millisecond
	}
	refspec := "+refs/heads/" + sp.Base + ":refs/heads/" + sp.Base
	args := []string{"-c", "protocol.ext.allow=always", "fetch", "-q", "--no-tags"}
	if sp.Depth > 0 {
		args = append(args, "--depth", strconv.Itoa(sp.Depth))
	}
	args = append(args, fmt.Sprintf("ext::%s pack-bridge %%S desktop:%s", sp.Runner, sp.RepoID), refspec)
	_, err = backoff.Retry(ctx, func() (struct{}, error) {
		_, e := x.Run(ctx, repo, args...)
		if errors.Is(e, ErrOffline) {
			return struct{}{}, backoff.Permanent(e)
		}
		return struct{}{}, e
	}, backoff.WithBackOff(backoff.NewConstantBackOff(interval)), backoff.WithMaxTries(uint(tries)),
		backoff.WithNotify(func(e error, _ time.Duration) { s.say("pack stream failed: %v", firstLine(e)) }))
	if err == nil {
		return false, nil
	}
	if s.Files == nil || errors.Is(err, ErrOffline) || ctx.Err() != nil {
		return false, fmt.Errorf("host fetch: %w", err)
	}
	s.say("pack stream failed %d times, falling back to git bundle", tries)
	return true, s.bundle(ctx, x, sp, repo, refspec)
}

func firstLine(err error) string {
	l, _, _ := strings.Cut(err.Error(), "\n")
	return l
}

// bundle carries the base branch's history in one file streamed through the host's file ops. A
// bundle holds the whole history whatever Depth says (git cannot bundle a shallow slice), so Depth
// only trims what the host keeps after its fetch.
func (s *Seeder) bundle(ctx context.Context, x Exec, sp SeedSpec, repo, refspec string) error {
	mirror, err := s.Mirrors.Path(sp.RepoID)
	if err != nil {
		return err
	}
	tmp, cleanup, err := fileservice.Host().TempDir("", "kira-seed-")
	if err != nil {
		return err
	}
	defer cleanup()
	file := filepath.Join(tmp, "seed.bundle")
	if _, err := s.Mirrors.Git.Run(ctx, mirror, nil, "bundle", "create", "-q", file, "refs/heads/"+sp.Base); err != nil {
		return fmt.Errorf("bundle create: %w", err)
	}
	f, info, err := fileservice.Host().Open(file)
	if err != nil {
		return err
	}
	defer f.Close()
	hostFile := path.Join(sp.WorkRoot, "tmp", sp.RepoID+".bundle")
	s.say("host: write bundle %s", hostFile)
	if err := s.Files.Write(ctx, sp.HostID, hostFile, f, info.Size); err != nil {
		return fmt.Errorf("bundle write: %w", err)
	}
	defer func() { _ = s.Files.Remove(ctx, sp.HostID, hostFile) }()
	args := []string{"fetch", "-q", "--no-tags"}
	if sp.Depth > 0 {
		args = append(args, "--depth", strconv.Itoa(sp.Depth))
	}
	if _, err := x.Run(ctx, repo, append(args, hostFile, refspec)...); err != nil {
		return fmt.Errorf("bundle fetch: %w", err)
	}
	return nil
}

// listed says git lists the task worktree; a host repo not made yet lists none.
func (s *Seeder) listed(ctx context.Context, x Exec, res SeedResult) (bool, error) {
	list, err := x.Run(ctx, res.Repo, "worktree", "list", "--porcelain")
	if err != nil {
		return false, fmt.Errorf("worktree list: %w", err)
	}
	return slices.Contains(strings.Split(list, "\n"), "worktree "+res.Worktree), nil
}

// worktree creates <WorkRoot>/wt/<repo>/<branch> unless git already lists it.
func (s *Seeder) worktree(ctx context.Context, x Exec, sp SeedSpec, res SeedResult) error {
	listed, err := s.listed(ctx, x, res)
	if err != nil {
		return err
	}
	if listed {
		s.say("worktree: %s exists", res.Worktree)
		return nil
	}
	args := []string{"worktree", "add", "-q"}
	_, existsErr := x.Run(ctx, res.Repo, "rev-parse", "--verify", "-q", "refs/heads/"+sp.Branch)
	if existsErr != nil {
		args = append(args, "-b", sp.Branch, res.Worktree, sp.Base)
	} else {
		args = append(args, res.Worktree, sp.Branch)
	}
	if _, err := x.Run(ctx, res.Repo, args...); err != nil {
		return fmt.Errorf("worktree add: %w", err)
	}
	s.say("worktree: %s on %s", res.Worktree, sp.Branch)
	return nil
}
