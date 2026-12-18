package gitclient

import (
	"log/slog"
	"path/filepath"
	"strings"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitpath"
	"github.com/kirathecat/kira-studio/internal/fileservice"
)

// Signal is one coalesced, debounced repository-change notification (repo.changed payload minus the
// repo id).
type Signal string

const (
	SignalRefsChanged     Signal = "refsChanged"
	SignalWorktreeChanged Signal = "worktreeChanged"
)

// debounceWindow is a leading-window debounce: it fires 200ms after the first event, so a
// continuous `git fetch --prune` cannot starve the signal.
const debounceWindow = 200 * time.Millisecond

// refIshNames are basenames (minus .lock) meaning "refs changed" directly inside commonDir or
// gitDir.
var refIshNames = map[string]bool{
	"HEAD":             true,
	"packed-refs":      true,
	"FETCH_HEAD":       true,
	"MERGE_HEAD":       true,
	"rebase-merge":     true,
	"rebase-apply":     true,
	"CHERRY_PICK_HEAD": true,
	"REVERT_HEAD":      true,
	"BISECT_LOG":       true,
	"sequencer":        true,
	// A hand-edited .git/config is the one out-of-app way to change a stack; writes are rare, so a
	// spurious refsChanged costs one cache drop.
	"config": true,
}

// stripLockSuffix undoes git's write-by-rename: the rename's source event names "<name>.lock",
// which a classifier must strip to see ref and index writes.
func stripLockSuffix(name string) string {
	return strings.TrimSuffix(name, ".lock")
}

// classify maps a changed path to a signal; both sides are NFC-normalized, else a non-ASCII repo
// path would silently kill the watcher.
func classify(summary RepoSummary, path string) (Signal, bool) {
	commonDir := gitpath.CleanNFC(summary.CommonDir)
	gitDir := gitpath.CleanNFC(summary.GitDir)
	path = gitpath.CleanNFC(path)

	for _, name := range []string{"refs", "reftable"} {
		root := filepath.Join(commonDir, name)
		if path == root || strings.HasPrefix(path, root+string(filepath.Separator)) {
			return SignalRefsChanged, true
		}
	}

	dir, base := filepath.Split(path)
	dir = filepath.Clean(dir)
	base = stripLockSuffix(base)

	if base == "index" && dir == gitDir {
		return SignalWorktreeChanged, true
	}
	if refIshNames[base] && (dir == commonDir || dir == gitDir) {
		return SignalRefsChanged, true
	}

	// A detached `worktree add` or `remove` writes only under commonDir/worktrees/<name>/, so the
	// rules above never match.
	if worktreesRoot := filepath.Join(commonDir, "worktrees"); path == worktreesRoot || strings.HasPrefix(path, worktreesRoot+string(filepath.Separator)) {
		return SignalRefsChanged, true
	}
	return "", false
}

type source interface {
	Events() <-chan fileservice.Event
	Close() error
}

// RepoWatcher watches one repository's .git directories and reports debounced signals; Close stops
// its goroutine and closes Signals.
type RepoWatcher struct {
	summary RepoSummary
	src     source

	out  chan Signal
	stop chan struct{}
	done chan struct{}

	closeOnce sync.Once
}

// NewRepoWatcher watches commonDir's top (HEAD, packed-refs, config), refs/**, reftable/,
// worktrees and each worktrees/<name> with its reftable/, plus gitDir's top when it
// differs; paths keep the spelling passed here.
func NewRepoWatcher(summary RepoSummary) (*RepoWatcher, error) {
	commonDir := gitpath.CleanNFC(summary.CommonDir)
	gitDir := gitpath.CleanNFC(summary.GitDir)
	roots := []string{summary.CommonDir}
	if gitDir != commonDir {
		roots = append(roots, summary.GitDir)
	}
	src, err := fileservice.Host().Watch(fileservice.WatchOptions{
		Names:    roots,
		MaxDepth: fileservice.Unlimited,
		SkipDir: func(p string) bool {
			if gitDir != commonDir && (p == gitDir || strings.HasPrefix(p, gitDir+string(filepath.Separator))) {
				return true
			}
			rel, err := filepath.Rel(commonDir, p)
			if err != nil {
				return true
			}
			rel = filepath.ToSlash(rel)
			if rel == "worktrees" || rel == "refs" || strings.HasPrefix(rel, "refs/") || rel == "reftable" {
				return false
			}
			if linked, ok := strings.CutPrefix(rel, "worktrees/"); ok {
				return strings.Contains(linked, "/") && !strings.HasSuffix(linked, "/reftable")
			}
			return true
		},
	})
	if err != nil {
		return nil, err
	}
	return newRepoWatcherWith(summary, src), nil
}

// newRepoWatcherWith is the shared constructor; watcher_test.go passes a fake source.
func newRepoWatcherWith(summary RepoSummary, src source) *RepoWatcher {
	w := &RepoWatcher{
		summary: summary,
		src:     src,
		out:     make(chan Signal, 2), // at most one of each kind pending per debounce firing.
		stop:    make(chan struct{}),
		done:    make(chan struct{}),
	}

	watchedPaths := []string{summary.CommonDir}
	if summary.GitDir != summary.CommonDir {
		watchedPaths = append(watchedPaths, summary.GitDir)
	}
	slog.Info("gitclient: repo watcher started", "scope", "watcher",
		"backend", fileservice.WatchBackend(), "paths", watchedPaths)

	go w.run()
	return w
}

// Signals is the debounced output (at most one refsChanged and one worktreeChanged per firing),
// closed once the watcher stops.
func (w *RepoWatcher) Signals() <-chan Signal { return w.out }

func (w *RepoWatcher) Close() error {
	w.closeOnce.Do(func() {
		close(w.stop)
		<-w.done
	})
	return w.src.Close()
}

func (w *RepoWatcher) emit(sig Signal) {
	select {
	case w.out <- sig:
	case <-w.stop:
	}
}

// run is the watcher's single goroutine: it owns the pending flags and debounce timer, so no lock
// is needed.
func (w *RepoWatcher) run() {
	defer close(w.done)
	defer close(w.out)

	var timer *time.Timer
	var timerC <-chan time.Time
	var pendingRefs, pendingWorktree bool

	armIfNeeded := func() {
		if timer == nil && (pendingRefs || pendingWorktree) {
			timer = time.NewTimer(debounceWindow)
			timerC = timer.C
		}
	}
	fire := func() {
		if pendingRefs {
			w.emit(SignalRefsChanged)
		}
		if pendingWorktree {
			w.emit(SignalWorktreeChanged)
		}
		pendingRefs, pendingWorktree = false, false
		timer, timerC = nil, nil
	}

	for {
		select {
		case ev, ok := <-w.src.Events():
			if !ok {
				return
			}
			if ev.Rescan {
				pendingRefs, pendingWorktree = true, true
			} else {
				switch sig, matched := classify(w.summary, ev.Path); {
				case matched && sig == SignalRefsChanged:
					pendingRefs = true
				case matched && sig == SignalWorktreeChanged:
					pendingWorktree = true
				}
			}
			armIfNeeded()

		case <-timerC:
			fire()

		case <-w.stop:
			if timer != nil {
				timer.Stop()
			}
			return
		}
	}
}
