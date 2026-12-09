// Package openedfiles turns external file opens (Open With, double-click, terminal path click) into
// tabs of one files window.
package openedfiles

import (
	"errors"
	"fmt"
	"log/slog"
	"path/filepath"
	"slices"
	"strings"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/codeworkspace"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/filetypes"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/packages/theme/src/i18n"
)

// WindowKeyPrefix marks the files window's key; its row is ephemeral.
const WindowKeyPrefix = "files-"

// ChannelArrived signals the files window that targets wait in Pending.
const ChannelArrived = "kira:openedFiles:arrived"

// IsWindowKey reports whether key names the files window.
func IsWindowKey(key string) bool { return strings.HasPrefix(key, WindowKeyPrefix) }

// coalesceDelay is how long a batch waits after the last openFile for more.
const coalesceDelay = 300 * time.Millisecond

// Target is one file to show: RepoID and RelPath inside an imported repository, else only Path.
type Target struct {
	Path    string `json:"path"`
	RepoID  string `json:"repoId"`
	RelPath string `json:"relPath"`
	// Line and Col place the cursor, 1-based; zero means none.
	Line int `json:"line,omitempty"`
	Col  int `json:"col,omitempty"`
}

// RepoLister is the imported-repository list.
type RepoLister interface {
	List() ([]model.CodeRepo, error)
}

// repoRoot is an imported repository with its symlink-resolved root, computed once per call.
type repoRoot struct {
	repo *model.CodeRepo
	root string
}

// resolveRepos resolves each root once; an unresolvable root is dropped.
func resolveRepos(repos []model.CodeRepo) []repoRoot {
	out := make([]repoRoot, 0, len(repos))
	for i := range repos {
		if root, err := fileservice.Host().Resolve(repos[i].Root); err == nil {
			out = append(out, repoRoot{repo: &repos[i], root: root})
		}
	}
	return out
}

// resolve accepts an existing regular file with a vocabulary extension and returns its absolute
// path; hidden repositories count, no repository is imported. anyTypeInRepo skips the extension
// filter inside repositories.
func resolve(path string, repos []repoRoot, anyTypeInRepo bool) (Target, string, error) {
	abs, err := filepath.Abs(path)
	if err != nil {
		return Target{}, "", err
	}
	supported := filetypes.Supports(abs)
	if !supported && !anyTypeInRepo {
		return Target{}, "", fmt.Errorf("unsupported extension %q", filepath.Ext(abs))
	}
	real, err := fileservice.Host().Resolve(abs)
	if err != nil {
		return Target{}, "", err
	}
	info, err := fileservice.Host().Stat(real)
	if err != nil {
		return Target{}, "", err
	}
	if !info.Mode.IsRegular() {
		return Target{}, "", errors.New("not a regular file")
	}
	var best *model.CodeRepo
	var bestRoot string
	for _, r := range repos {
		if !within(r.root, real) {
			continue
		}
		if best == nil || len(r.root) > len(bestRoot) {
			best, bestRoot = r.repo, r.root
		}
	}
	if best == nil {
		if !supported {
			return Target{}, "", fmt.Errorf("unsupported extension %q", filepath.Ext(abs))
		}
		return Target{Path: abs}, abs, nil
	}
	rel, err := filepath.Rel(bestRoot, real)
	if err != nil {
		return Target{}, "", err
	}
	files, err := codeworkspace.Files(best.Root)
	if err != nil {
		return Target{}, "", err
	}
	if _, err := files.Path(filepath.ToSlash(rel)); err != nil {
		return Target{}, "", err
	}
	return Target{RepoID: best.ID, RelPath: filepath.ToSlash(rel)}, abs, nil
}

func within(root, p string) bool {
	return p == root || strings.HasPrefix(p, strings.TrimSuffix(root, string(filepath.Separator))+string(filepath.Separator))
}

// Service coalesces, resolves, then opens the files window with the targets.
type Service struct {
	Repos RepoLister
	// OpenWindow opens a new window under key; BindShell sets it.
	OpenWindow func(key string)
	// FocusWindow raises key's window; false when none is live.
	FocusWindow func(key string) bool
	// SetWindowTitle titles key's window.
	SetWindowTitle func(key, title string)
	// Events signals a live files window that targets arrived.
	Events interface {
		EmitTo(windowKey, name string, data any)
	}

	co      *Coalescer
	openMu  sync.Mutex
	mu      sync.Mutex
	pending map[string][]Target
	// filesKey is the live files window's key, "" when none.
	filesKey string
	// opened holds every loose path delivered to the live files window: the only ones Write saves.
	opened map[string]struct{}
}

// ErrNotOpened means Write got a path the files window was never given.
var ErrNotOpened = errors.New("openedfiles: path was not opened in the files window")

// ErrBadPath means Write got a path that is not absolute, clean and of a supported type.
var ErrBadPath = errors.New("openedfiles: bad path")

func New(repos RepoLister) *Service { return NewWithAfter(repos, RealAfter) }

// NewWithAfter is New with an injected timer.
func NewWithAfter(repos RepoLister, after After) *Service {
	s := &Service{Repos: repos, pending: map[string][]Target{}, opened: map[string]struct{}{}}
	s.co = NewCoalescer(coalesceDelay, after, s.Open)
	return s
}

// Add queues one externally opened path; the batch lands in the files window.
func (s *Service) Add(path string) {
	if path != "" {
		s.co.Add(path)
	}
}

// Close drops any batch still waiting; called at teardown.
func (s *Service) Close() { s.co.Close() }

// Open shows qualifying paths; others are logged and skipped, and none opens no window.
func (s *Service) Open(paths []string) {
	repos := resolveRepos(s.repos())
	var targets []Target
	for _, p := range paths {
		t, _, err := resolve(p, repos, false)
		if err != nil {
			slog.Warn("opened files: skip path", "scope", "openedfiles", "path", p, "err", err)
			continue
		}
		targets = append(targets, t)
	}
	s.deliver(targets)
}

// deliver picks the live files window, else a new one. Focus, open, title and emit run outside mu:
// Forget takes mu from WindowClosing.
func (s *Service) deliver(targets []Target) {
	if len(targets) == 0 || s.OpenWindow == nil {
		return
	}
	s.openMu.Lock()
	defer s.openMu.Unlock()
	s.mu.Lock()
	for _, t := range targets {
		if t.RepoID == "" {
			s.opened[t.Path] = struct{}{}
		}
	}
	key := s.filesKey
	if key != "" {
		s.pending[key] = append(s.pending[key], targets...)
	}
	s.mu.Unlock()
	if key != "" && s.FocusWindow != nil && s.FocusWindow(key) {
		if s.Events != nil {
			s.Events.EmitTo(key, ChannelArrived, nil)
		}
		return
	}
	s.mu.Lock()
	fresh := targets
	if key != "" {
		fresh = s.pending[key]
		delete(s.pending, key)
	}
	key = WindowKeyPrefix + ids.NewID()
	s.pending[key] = fresh
	s.filesKey = key
	s.mu.Unlock()
	s.OpenWindow(key)
	if s.SetWindowTitle != nil {
		s.SetWindowTitle(key, i18n.T("backend.space.openedFiles.window.title", nil))
	}
}

// Pending returns windowKey's targets once; a second call returns none.
func (s *Service) Pending(windowKey string) []Target {
	s.mu.Lock()
	defer s.mu.Unlock()
	t := s.pending[windowKey]
	delete(s.pending, windowKey)
	return slices.Clone(t)
}

// Forget drops windowKey's targets: the window closed before its page pulled them.
func (s *Service) Forget(windowKey string) {
	s.mu.Lock()
	delete(s.pending, windowKey)
	if s.filesKey == windowKey {
		s.filesKey = ""
		clear(s.opened)
	}
	s.mu.Unlock()
}

// checkPath accepts an absolute, clean path with a vocabulary extension.
func checkPath(path string) error {
	if !filepath.IsAbs(path) || filepath.Clean(path) != path {
		return errors.New("path must be absolute and clean")
	}
	if !filetypes.Supports(path) {
		return fmt.Errorf("unsupported extension %q", filepath.Ext(path))
	}
	return nil
}

// Read reads a standalone file for the viewer: absolute, clean path with a vocabulary extension;
// the filter only scopes this call.
func (s *Service) Read(path string) (codeworkspace.FileContent, error) {
	if err := checkPath(path); err != nil {
		return codeworkspace.FileContent{}, err
	}
	return codeworkspace.ReadFile(fileservice.Host(), path)
}

// Write saves text over a loose file this process delivered to the files window, when its hash
// equals baseHash. The write goes through a Service rooted at the file's folder that refuses a
// symlink, hard-linked or special leaf.
func (s *Service) Write(path, text, baseHash string) (string, error) {
	if err := checkPath(path); err != nil {
		return "", fmt.Errorf("%w: %w", ErrBadPath, err)
	}
	s.mu.Lock()
	_, ok := s.opened[path]
	s.mu.Unlock()
	if !ok {
		return "", ErrNotOpened
	}
	svc, err := fileservice.New(fileservice.Policy{
		Root: filepath.Dir(path), Existing: true, Symlinks: fileservice.Refuse, PlainOnly: true,
	})
	if err != nil {
		return "", err
	}
	return codeworkspace.WriteFile(svc, filepath.Base(path), text, baseHash)
}
