package ade

import (
	"context"
	"log/slog"
	"strings"
	"sync"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/packages/theme/src/i18n"
)

// Task Files windows are ephemeral and in memory: a relaunch never restores one.

// FilesWindowKeyPrefix starts every Files window key.
const FilesWindowKeyPrefix = "adefiles-"

// IsFilesWindowKey reports whether key names a Files window.
func IsFilesWindowKey(key string) bool { return strings.HasPrefix(key, FilesWindowKeyPrefix) }

// filesEntry is one open Files window: the branch row it shows and a path to open at boot.
type filesEntry struct {
	taskID, branchID string
	pending          *adewire.FileOpen
}

// filesWindows maps window keys to branch rows and back.
type filesWindows struct {
	mu       sync.Mutex
	byKey    map[string]*filesEntry
	byBranch map[string]string
}

func (f *filesWindows) add(key string, e filesEntry) {
	f.mu.Lock()
	defer f.mu.Unlock()
	if f.byKey == nil {
		f.byKey, f.byBranch = map[string]*filesEntry{}, map[string]string{}
	}
	f.byKey[key], f.byBranch[e.branchID] = &e, key
}

func (f *filesWindows) keyOf(branchID string) (string, bool) {
	f.mu.Lock()
	defer f.mu.Unlock()
	key, ok := f.byBranch[branchID]
	return key, ok
}

// keysOfTask lists the keys of the task's Files windows.
func (f *filesWindows) keysOfTask(taskID string) []string {
	f.mu.Lock()
	defer f.mu.Unlock()
	var keys []string
	for key, e := range f.byKey {
		if e.taskID == taskID {
			keys = append(keys, key)
		}
	}
	return keys
}

// setPending replaces key's pending open.
func (f *filesWindows) setPending(key string, open *adewire.FileOpen) {
	f.mu.Lock()
	defer f.mu.Unlock()
	if e, ok := f.byKey[key]; ok {
		e.pending = open
	}
}

// target reads key's entry; a pending open is handed out once.
func (f *filesWindows) target(key string) (adewire.TaskFilesWindowTarget, bool) {
	f.mu.Lock()
	defer f.mu.Unlock()
	e, ok := f.byKey[key]
	if !ok {
		return adewire.TaskFilesWindowTarget{}, false
	}
	t := adewire.TaskFilesWindowTarget{TaskID: e.taskID, BranchID: e.branchID, Open: e.pending}
	e.pending = nil
	return t, true
}

func (f *filesWindows) remove(key string) (string, bool) {
	f.mu.Lock()
	defer f.mu.Unlock()
	e, ok := f.byKey[key]
	if ok {
		delete(f.byKey, key)
		delete(f.byBranch, e.branchID)
		return e.branchID, true
	}
	return "", false
}

// FilesWindowOpen is OpenFilesWindow's outcome: Existing means only focus Key.
type FilesWindowOpen struct {
	Key      string
	Title    string
	Order    int
	Existing bool
}

// OpenFilesWindow records the branch row's Files window, or reports the open one. open, when set,
// is the path to show: pending for the window either way, and the caller's to emit for an
// existing one.
func (b *TaskBoard) OpenFilesWindow(_ context.Context, branchID string, open *adewire.FileOpen) (FilesWindowOpen, error) {
	if b.deps.Windows == nil {
		return FilesWindowOpen{}, invalid("files windows are not available")
	}
	sb, err := b.deps.Tasks.GetBranch(branchID)
	if err != nil {
		return FilesWindowOpen{}, err
	}
	mu := b.taskMu(sb.TaskID)
	mu.Lock()
	defer mu.Unlock()
	tc, err := b.loadTaskCtx(sb.TaskID)
	if err != nil {
		return FilesWindowOpen{}, err
	}
	if sb.CodeRepoID == "" {
		return FilesWindowOpen{}, invalid("the branch has no code repository")
	}
	if key, ok := b.filesWin.keyOf(sb.ID); ok {
		// The window may not listen yet; it drains this once after subscribing.
		if open != nil {
			b.filesWin.setPending(key, open)
		}
		return FilesWindowOpen{Key: key, Existing: true}, nil
	}
	records, err := b.deps.Windows.List()
	if err != nil {
		return FilesWindowOpen{}, err
	}
	order := 0
	for _, r := range records {
		if r.Order >= order {
			order = r.Order + 1
		}
	}
	key := FilesWindowKeyPrefix + ids.NewID()
	if err := b.deps.Windows.Create(model.WindowRecord{Key: key, Order: order}); err != nil {
		return FilesWindowOpen{}, err
	}
	b.filesWin.add(key, filesEntry{taskID: sb.TaskID, branchID: sb.ID, pending: open})
	branch := sb.Name
	if branch == "" {
		branch = b.repoNick(tc, sb)
	}
	title := i18n.T("backend.space.ade.filesWindow.title", map[string]string{"task": taskTitle(tc.task, tc.branches), "branch": branch})
	return FilesWindowOpen{Key: key, Title: title, Order: order}, nil
}

// FilesWindowTarget returns the branch row a Files window shows, nil if none.
func (b *TaskBoard) FilesWindowTarget(key string) *adewire.TaskFilesWindowTarget {
	t, ok := b.filesWin.target(key)
	if !ok {
		return nil
	}
	return &t
}

// ForgetFilesWindow drops key's registration and releases its branch row's file session; a native
// close skips unmount.
func (b *TaskBoard) ForgetFilesWindow(key string) {
	branchID, ok := b.filesWin.remove(key)
	if !ok {
		return
	}
	if err := b.deps.Windows.Delete(key); err != nil {
		slog.Warn("ade: drop files window row", "scope", "ade", "key", key, "err", err)
	}
	b.TaskFilesClose(branchID)
}

func (b *TaskBoard) filesWindowKeys(taskID string) []string { return b.filesWin.keysOfTask(taskID) }
