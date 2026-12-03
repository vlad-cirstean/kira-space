package gitclient

import (
	"context"
	"errors"
	"strings"
	"sync"
	"sync/atomic"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitpath"
)

// HeadState is the wire shape crossing as RepoSummary.Head.
type HeadState struct {
	Kind string `json:"kind"` // "branch" | "detached" | "unborn"
	Name string `json:"name,omitempty"`
	SHA  string `json:"sha,omitempty"`
}

// RepoSummary is one repository's identity, matching @kira/git-ipc's RepoSummary.
type RepoSummary struct {
	RepoID           string    `json:"repoId"`
	Root             string    `json:"root"`
	GitDir           string    `json:"gitDir"`
	CommonDir        string    `json:"commonDir"`
	IsBare           bool      `json:"isBare"`
	IsLinkedWorktree bool      `json:"isLinkedWorktree"`
	Head             HeadState `json:"head"`
}

const maxConcurrentReads = 4

// Repo is an open repository behind a reader-writer gate: Write is exclusive, Read is bounded by
// maxConcurrentReads and never overlaps a Write.
type Repo struct {
	Summary RepoSummary

	runner  Runner
	gitPath atomic.Pointer[string]

	mu      sync.Mutex
	writing bool
	readers int
	// pendingWriters counts waiting Writes; Read refuses new readers while it is non-zero, so a
	// Write is not starved.
	pendingWriters int
	waitCh         chan struct{}
}

// Runner returns this repo's spawn seam; logsession and catfile spawn long-lived processes outside
// the gate.
func (r *Repo) Runner() Runner { return r.runner }

// Writing reports whether a Write is in progress; auto-fetch skips while an op holds the write
// queue.
func (r *Repo) Writing() bool {
	r.mu.Lock()
	defer r.mu.Unlock()
	return r.writing
}

// GitPath returns the resolved git binary path this repo spawns.
func (r *Repo) GitPath() string { return *r.gitPath.Load() }

// SetGitPath repoints later spawns at a changed git.path setting.
func (r *Repo) SetGitPath(p string) { r.gitPath.Store(&p) }

func NewRepo(summary RepoSummary, runner Runner, gitPath string) *Repo {
	r := &Repo{
		Summary: summary,
		runner:  runner,
		waitCh:  make(chan struct{}),
	}
	r.SetGitPath(gitPath)
	return r
}

// ErrCancelled is returned by Read/Write when ctx ends before access; no process was spawned.
var ErrCancelled = errors.New("gitclient: cancelled waiting for the repository's write/read gate")

// notifyLocked wakes goroutines parked in Read/Write; call it with mu held.
func (r *Repo) notifyLocked() {
	close(r.waitCh)
	r.waitCh = make(chan struct{})
}

// Write runs fn with exclusive access to this repo — no concurrent Read, no concurrent Write.
func (r *Repo) Write(ctx context.Context, fn func(ctx context.Context) error) error {
	// Registered pending for the whole wait; exiting wakes readers parked on the old waitCh when a
	// cancelled Write drops pendingWriters to zero.
	r.mu.Lock()
	r.pendingWriters++
	r.mu.Unlock()
	defer func() {
		r.mu.Lock()
		r.pendingWriters--
		r.notifyLocked()
		r.mu.Unlock()
	}()

	for {
		r.mu.Lock()
		if !r.writing && r.readers == 0 {
			r.writing = true
			r.mu.Unlock()
			break
		}
		wait := r.waitCh
		r.mu.Unlock()
		select {
		case <-wait:
		case <-ctx.Done():
			return ErrCancelled
		}
	}
	defer func() {
		r.mu.Lock()
		r.writing = false
		r.notifyLocked()
		r.mu.Unlock()
	}()
	return fn(ctx)
}

// Read runs fn with a read slot, never alongside a Write.
func (r *Repo) Read(ctx context.Context, fn func(ctx context.Context) error) error {
	for {
		r.mu.Lock()
		if !r.writing && r.pendingWriters == 0 && r.readers < maxConcurrentReads {
			r.readers++
			r.mu.Unlock()
			break
		}
		wait := r.waitCh
		r.mu.Unlock()
		select {
		case <-wait:
		case <-ctx.Done():
			return ErrCancelled
		}
	}
	defer func() {
		r.mu.Lock()
		r.readers--
		r.notifyLocked()
		r.mu.Unlock()
	}()
	return fn(ctx)
}

// WorktreeIdentity answers dir's git dir and common dir (they differ in a linked worktree),
// NFC-canonicalized.
func WorktreeIdentity(ctx context.Context, runner Runner, gitPath, dir string) (gitDir, commonDir string, err error) {
	gitDir, err = revParseLine(ctx, runner, gitPath, dir, "--path-format=absolute", "--absolute-git-dir")
	if err != nil {
		return "", "", err
	}
	commonDir, err = revParseLine(ctx, runner, gitPath, dir, "--path-format=absolute", "--git-common-dir")
	if err != nil {
		return "", "", err
	}
	// NFC-canonicalized, not just Cleaned: RepoID derives from root and gitDir, so two spellings
	// would yield two registry keys and watchers.
	gitDir = gitpath.CleanNFC(gitDir)
	commonDir = gitpath.CleanNFC(commonDir)
	return gitDir, commonDir, nil
}

// Identify runs the `rev-parse` queries behind a RepoSummary; each value is one trimmed line.
func Identify(ctx context.Context, runner Runner, gitPath, path string) (RepoSummary, error) {
	isBare, err := revParseBool(ctx, runner, gitPath, path, "--is-bare-repository")
	if err != nil {
		return RepoSummary{}, err
	}

	gitDir, commonDir, err := WorktreeIdentity(ctx, runner, gitPath, path)
	if err != nil {
		return RepoSummary{}, err
	}

	root := ""
	if !isBare {
		root, err = revParseLine(ctx, runner, gitPath, path, "--show-toplevel")
		if err != nil {
			return RepoSummary{}, err
		}
		root = gitpath.CleanNFC(root)
	}

	head, err := ResolveHead(ctx, runner, gitPath, path)
	if err != nil {
		return RepoSummary{}, err
	}

	// CleanNFC keeps RepoID stable across spellings. `repo.open` passes a repoId as a path:
	// Identify(root) works, Identify(gitDir) fails.
	repoID := gitDir
	if !isBare {
		repoID = root
	}

	return RepoSummary{
		RepoID: repoID,
		Root:   root, GitDir: gitDir, CommonDir: commonDir,
		IsBare: isBare,
		// A linked worktree's git-dir lives under <commonDir>/worktrees/<name>; the main worktree's
		// is the commonDir; a bare repo is never linked.
		IsLinkedWorktree: !isBare && gitDir != commonDir,
		Head:             head,
	}, nil
}

func revParseLine(ctx context.Context, runner Runner, gitPath, dir string, args ...string) (string, error) {
	argv := append([]string{"rev-parse"}, args...)
	res, err := Run(ctx, runner, gitPath, Spec{Dir: dir, Args: argv, ReadOnly: true})
	if cerr := Classify(ctx, argv, res, err); cerr != nil {
		return "", cerr
	}
	return strings.TrimSpace(string(res.Stdout)), nil
}

func revParseBool(ctx context.Context, runner Runner, gitPath, dir string, flag string) (bool, error) {
	line, err := revParseLine(ctx, runner, gitPath, dir, flag)
	if err != nil {
		return false, err
	}
	return line == "true", nil
}

// ResolveHead gives HeadState: a resolving symbolic ref is a branch, a non-resolving one unborn,
// none detached; exported so gitsession can re-run it.
func ResolveHead(ctx context.Context, runner Runner, gitPath, dir string) (HeadState, error) {
	// Plain `symbolic-ref -q HEAD`, stripped by hand: `--short` returns "heads/<b>" when a tag
	// shares the branch name (git 2.43).
	symArgs := []string{"symbolic-ref", "-q", "HEAD"}
	symRes, symErr := Run(ctx, runner, gitPath, Spec{Dir: dir, Args: symArgs, ReadOnly: true, OKExits: []int{1}})
	if symErr != nil {
		return HeadState{}, Classify(ctx, symArgs, symRes, symErr)
	}

	if symRes.ExitCode == 0 {
		name := strings.TrimPrefix(strings.TrimSpace(string(symRes.Stdout)), "refs/heads/")
		verifyArgs := []string{"rev-parse", "-q", "--verify", "HEAD"}
		verifyRes, verifyErr := Run(ctx, runner, gitPath, Spec{Dir: dir, Args: verifyArgs, ReadOnly: true, OKExits: []int{1}})
		if verifyErr != nil {
			return HeadState{}, Classify(ctx, verifyArgs, verifyRes, verifyErr)
		}
		if verifyRes.ExitCode == 0 {
			return HeadState{Kind: "branch", Name: name}, nil
		}
		// "-q --verify" exits 1 for a missing ref: an unborn branch; other codes are failures.
		if verifyRes.ExitCode != 1 {
			return HeadState{}, Classify(ctx, verifyArgs, verifyRes, nil)
		}
		return HeadState{Kind: "unborn", Name: name}, nil
	}

	// symbolic-ref -q exits exactly 1 with no stderr for a detached HEAD; any other exit is a real
	// failure and goes through Classify.
	if symRes.ExitCode != 1 {
		return HeadState{}, Classify(ctx, symArgs, symRes, nil)
	}
	sha, err := revParseLine(ctx, runner, gitPath, dir, "HEAD")
	if err != nil {
		return HeadState{}, err
	}
	return HeadState{Kind: "detached", SHA: sha}, nil
}
