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

// filesWindows maps window keys to tasks and back.
type filesWindows struct {
	mu     sync.Mutex
	byKey  map[string]string
	byTask map[string]string
}

func (f *filesWindows) add(key, taskID string) {
	f.mu.Lock()
	defer f.mu.Unlock()
	if f.byKey == nil {
		f.byKey, f.byTask = map[string]string{}, map[string]string{}
	}
	f.byKey[key], f.byTask[taskID] = taskID, key
}

func (f *filesWindows) keyOf(taskID string) (string, bool) {
	f.mu.Lock()
	defer f.mu.Unlock()
	key, ok := f.byTask[taskID]
	return key, ok
}

func (f *filesWindows) taskOf(key string) (string, bool) {
	f.mu.Lock()
	defer f.mu.Unlock()
	taskID, ok := f.byKey[key]
	return taskID, ok
}

func (f *filesWindows) remove(key string) (string, bool) {
	f.mu.Lock()
	defer f.mu.Unlock()
	taskID, ok := f.byKey[key]
	if ok {
		delete(f.byKey, key)
		delete(f.byTask, taskID)
	}
	return taskID, ok
}

// FilesWindowOpen is OpenFilesWindow's outcome: Existing means only focus Key.
type FilesWindowOpen struct {
	Key      string
	Title    string
	Order    int
	Existing bool
}

// OpenFilesWindow records the task's Files window, or reports the open one.
func (b *TaskBoard) OpenFilesWindow(_ context.Context, taskID string) (FilesWindowOpen, error) {
	if b.deps.Windows == nil {
		return FilesWindowOpen{}, invalid("files windows are not available")
	}
	mu := b.taskMu(taskID)
	mu.Lock()
	defer mu.Unlock()
	tc, err := b.loadTaskCtx(taskID)
	if err != nil {
		return FilesWindowOpen{}, err
	}
	if key, ok := b.filesWin.keyOf(taskID); ok {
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
	b.filesWin.add(key, taskID)
	title := i18n.T("backend.space.ade.filesWindow.title", map[string]string{"task": taskTitle(tc.task, tc.branches)})
	return FilesWindowOpen{Key: key, Title: title, Order: order}, nil
}

// FilesWindowTarget returns the task a Files window shows, nil if none.
func (b *TaskBoard) FilesWindowTarget(key string) *adewire.TaskFilesWindowTarget {
	taskID, ok := b.filesWin.taskOf(key)
	if !ok {
		return nil
	}
	return &adewire.TaskFilesWindowTarget{TaskID: taskID}
}

// ForgetFilesWindow drops key's registration and releases its task's file sessions; a native close
// skips unmount.
func (b *TaskBoard) ForgetFilesWindow(key string) {
	taskID, ok := b.filesWin.remove(key)
	if !ok {
		return
	}
	if err := b.deps.Windows.Delete(key); err != nil {
		slog.Warn("ade: drop files window row", "scope", "ade", "key", key, "err", err)
	}
	branches, err := b.deps.Tasks.BranchesOfTask(taskID)
	if err != nil {
		return
	}
	for _, br := range branches {
		b.TaskFilesClose(br.ID)
	}
}

func (b *TaskBoard) filesWindowKey(taskID string) (string, bool) { return b.filesWin.keyOf(taskID) }
