package gitclient

import (
	"context"
	"errors"
	"strings"
	"sync"
	"sync/atomic"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitpath"
)

// HeadState is the wire shape crossing as RepoSummary.Head — structurally matching @kira/git-ipc's
// own HeadState union (contract.ts).
type HeadState struct {
	Kind string `json:"kind"` // "branch" | "detached" | "unborn"
	Name string `json:"name,omitempty"`
	SHA  string `json:"sha,omitempty"`
}

// RepoSummary is one repository's identity, exactly the fields P1's own exit criteria name:
// "root, git dir, common dir, bare, linked-worktree, HEAD" (§7). Structurally matches
// @kira/git-ipc's own RepoSummary.
type RepoSummary struct {
	RepoID           string    `json:"repoId"`
	Root             string    `json:"root"`
	GitDir           string    `json:"gitDir"`
	CommonDir        string    `json:"commonDir"`
	IsBare           bool      `json:"isBare"`
	IsLinkedWorktree bool      `json:"isLinkedWorktree"`
	Head             HeadState `json:"head"`
}

// maxConcurrentReads bounds a repo's own read pool. Small on purpose: every real read this app
// runs against one repository is a single `git` process, and git itself already serialises on its
// own index/ref locks — this bound exists to cap how many such processes pile up concurrently
// against one repository, not to maximise throughput.
const maxConcurrentReads = 4

// Repo is one open repository: its identity plus the concurrency discipline every operation
// against it goes through — a reader-writer gate, not two independent pools: Write needs the
// repository entirely to itself (no concurrent Read, no concurrent Write), Read bounds itself to
// maxConcurrentReads but never runs alongside a Write. A blocked Read or Write retries against a
// closed-and-replaced `waitCh` rather than parking on a single channel's own token (repo_test.go's
// own reasoning: acquiring a *set* of N tokens for Write, from the same pool Read draws single
// tokens would wait on each other forever), which is the standard broadcast-and-recheck shape for
// a condition variable that must also honour ctx cancellation (sync.Cond itself has no
// context-aware Wait to build that on).
type Repo struct {
	Summary RepoSummary

	runner  Runner
	gitPath atomic.Pointer[string]

	mu      sync.Mutex
	writing bool
	readers int
	// pendingWriters is how many Write calls are currently waiting for their turn — not
	// whether one holds the gate (writing already tracks that). Read's own admission check refuses
	// a NEW reader whenever this is non-zero, so continuous overlapping reads cannot starve a
	// pending Write forever: once one is waiting, the reader pool only drains, it never refills,
	// until that Write gets its turn (or gives up). A reader already admitted keeps running
	// unaffected — this only changes who gets ADMITTED next.
	pendingWriters int
	waitCh         chan struct{}
}

// Runner returns this repo's own spawn seam — G3's logsession/catfile need it directly (their
// long-lived processes are spawned outside Read/Write's gate, D10 dec 2), rather than duplicating
// what Repo was already constructed with.
func (r *Repo) Runner() Runner { return r.runner }

// Writing reports whether this repo is currently inside a Write call — G7 D11/D23's own auto-fetch
// guardrail ("never while another op holds the write queue"), the one caller outside this file.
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

// ErrCancelled is returned by Read/Write when ctx is done before access was ever granted —
// distinct from a git error, since no process was spawned at all.
var ErrCancelled = errors.New("gitclient: cancelled waiting for the repository's write/read gate")

// notifyLocked wakes every goroutine currently parked in Read/Write's select below — called with
// mu held, after writing/readers changes in a way that might let a waiter proceed.
func (r *Repo) notifyLocked() {
	close(r.waitCh)
	r.waitCh = make(chan struct{})
}

// Write runs fn with exclusive access to this repo — no concurrent Read, no concurrent Write. No
// operation in P1 actually calls this yet (§0.2: no porcelain, no mutating command); it exists now
// so a later phase's first real write has nowhere else to go.
func (r *Repo) Write(ctx context.Context, fn func(ctx context.Context) error) error {
	// Registered as pending for the whole wait, not just while holding the gate —
	// this is the signal Read's own admission check refuses a new reader against. notifyLocked on
	// the way out covers the ctx-cancellation exit below too: a reader parked on the OLD waitCh
	// must be woken to recheck once this Write gives up and pendingWriters drops back to zero, or
	// it would otherwise have no reason to ever wake on its own.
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

// Read runs fn with one of maxConcurrentReads slots — many can run at once, bounded, and never
// alongside a Write. Also refuses admission whenever a Write is pending (Repo.pendingWriters),
// even though !writing still holds — a Write waiting for the CURRENT readers to drain must not be
// joined by new ones indefinitely; an already-admitted reader is unaffected and keeps running.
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

// WorktreeIdentity answers dir's absolute git dir and common dir — the two rev-parse lines a
// linked worktree is told apart by (gitDir != commonDir), NFC-canonicalized the same way
// Identify canonicalizes them (G27 D5a).
func WorktreeIdentity(ctx context.Context, runner Runner, gitPath, dir string) (gitDir, commonDir string, err error) {
	gitDir, err = revParseLine(ctx, runner, gitPath, dir, "--path-format=absolute", "--absolute-git-dir")
	if err != nil {
		return "", "", err
	}
	commonDir, err = revParseLine(ctx, runner, gitPath, dir, "--path-format=absolute", "--git-common-dir")
	if err != nil {
		return "", "", err
	}
	// gitDir/commonDir are canonicalized to NFC, not just Cleaned -- they are absolute
	// directory paths, and RepoID derives from root/gitDir, so this one edit is what
	// keeps two on-disk spellings of the same repository from producing two RepoEntry's worth of
	// registry keys, watchers, and cat-file processes.
	gitDir = gitpath.CleanNFC(gitDir)
	commonDir = gitpath.CleanNFC(commonDir)
	return gitDir, commonDir, nil
}

// Identify runs the handful of `rev-parse` queries that make up a RepoSummary — line-based
// output only (§0.2: this is not a porcelain parser; every value here is a single trimmed line
// from a query whose shape `rev-parse` fixes).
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

	// repoID is normalized for free by the gitpath.CleanNFC calls above -- root and gitDir are
	// both already NFC by the time this reads them, which is what makes RepoID a stable registry/
	// DB key across two on-disk spellings of one repository.
	//
	// RepoID is the worktree root for a non-bare repo, the git dir for a bare one. `repo.open`
	// is fed a repoId straight back as a path on rehydration (App.vue's own persisted-state path,
	// and the KIRA_REPO dev seed) — Identify(root) works, Identify(gitDir) does not
	// ("fatal: this operation must be run in a work tree"). A bare repo has no root at all
	// (Root == ""), so it keeps keying on gitDir — collapsing every bare repo onto one key is
	// exactly what the choice of gitDir was protecting against, and staying on gitDir here
	// preserves that.
	repoID := gitDir
	if !isBare {
		repoID = root
	}

	return RepoSummary{
		RepoID: repoID,
		Root:   root, GitDir: gitDir, CommonDir: commonDir,
		IsBare: isBare,
		// A linked worktree's own git-dir lives under <commonDir>/worktrees/<name>, distinct from
		// the main worktree's (whose git-dir IS the commonDir) — no separate query needed, this
		// falls straight out of the two paths rev-parse already gave us. A bare repo has no
		// worktree at all, so it is never "linked" regardless of what the path comparison says.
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

// ResolveHead determines HeadState per RepoSummary.Head's own three-way union: a symbolic ref
// that resolves is a branch, one that does not is an unborn branch (nothing committed yet), and no
// symbolic ref at all is a detached HEAD at a bare sha. Exported so gitsession.RepoEntry
// can re-run it after a ref change instead of trusting the value Identify froze at open — Identify
// itself is unchanged, still the only caller inside this package.
func ResolveHead(ctx context.Context, runner Runner, gitPath, dir string) (HeadState, error) {
	// Plain `symbolic-ref -q HEAD` (the full "refs/heads/<b>"), --short's own ref-path
	// prefix stripped by hand below — `--short` shortens AMBIGUOUSLY: when a tag shares the
	// branch's own name, it returns "heads/<b>" instead of "<b>" (verified against real git
	// 2.43), which `status`/`refs.list` never do, desyncing every comparison against their own
	// plain "<b>" answer (gitsession's own pull lookups among them).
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
		// "-q --verify" exits exactly 1 for a ref that does not exist: an unborn branch. Any other
		// code (a signal kill, a cancel) is a failure, not an unborn branch.
		if verifyRes.ExitCode != 1 {
			return HeadState{}, Classify(ctx, verifyArgs, verifyRes, nil)
		}
		return HeadState{Kind: "unborn", Name: name}, nil
	}

	// symbolic-ref -q exits exactly 1 with no stderr for a detached HEAD (not an error condition,
	// "-q" is what keeps it off stderr entirely) — any other exit code is a real failure
	// (permission denied, not a repository at all) and goes through Classify like everything else.
	if symRes.ExitCode != 1 {
		return HeadState{}, Classify(ctx, symArgs, symRes, nil)
	}
	sha, err := revParseLine(ctx, runner, gitPath, dir, "HEAD")
	if err != nil {
		return HeadState{}, err
	}
	return HeadState{Kind: "detached", SHA: sha}, nil
}
