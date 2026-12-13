package ade

import (
	"context"
	"errors"
	"fmt"
	"log/slog"
	"strings"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adeflow"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
)

// workflowsEmitDelay coalesces a write and its watcher echo into one event.
const workflowsEmitDelay = 250 * time.Millisecond

// wfErr maps writer caller mistakes to ErrInvalidInput; ErrWorkflowChanged (stale save) maps to
// E_CONFLICT.
var ErrWorkflowChanged = errors.New("ade: workflow changed")

func wfErr(err error) error {
	if errors.Is(err, adeflow.ErrConflict) {
		return fmt.Errorf("%w: %s", ErrWorkflowChanged, strings.TrimPrefix(err.Error(), "configfs: conflict: "))
	}
	if errors.Is(err, adeflow.ErrInvalid) {
		return fmt.Errorf("%w: %s", ErrInvalidInput, strings.TrimPrefix(err.Error(), "configfs: invalid: "))
	}
	return err
}

func (b *TaskBoard) scheduleWorkflows() {
	b.mu.Lock()
	defer b.mu.Unlock()
	if b.wfTimer != nil {
		b.wfTimer.Stop()
	}
	b.wfTimer = time.AfterFunc(workflowsEmitDelay, func() {
		b.runTracked(func() {
			if b.deps.OnWorkflows != nil {
				b.deps.OnWorkflows()
			}
		})
	})
}

// List records valid files as last-valid before the channel fires.
func (b *TaskBoard) workflowsFileChanged() {
	b.deps.Workflows.List(nil)
	b.scheduleWorkflows()
}

func (b *TaskBoard) playbookEntry(e adewire.PlaybookEntry, err error) (adewire.PlaybookEntry, error) {
	if err != nil {
		return adewire.PlaybookEntry{}, wfErr(err)
	}
	b.scheduleWorkflows()
	return e, nil
}

// PlaybookText returns one playbook file's raw text.
func (b *TaskBoard) PlaybookText(_ context.Context, file string) (adewire.PlaybookText, error) {
	t, err := b.deps.Workflows.Playbooks().Text(file)
	return t, wfErr(err)
}

// SavePlaybook writes the text as given.
func (b *TaskBoard) SavePlaybook(_ context.Context, args adewire.SavePlaybookArgs) (adewire.PlaybookEntry, error) {
	return b.playbookEntry(b.deps.Workflows.Playbooks().Save(args.FileName, args.BaseHash, args.Text))
}

// ImportPlaybook adds a playbook from a .md file, or from a workflow .yaml file, converted.
func (b *TaskBoard) ImportPlaybook(_ context.Context, args adewire.ImportPlaybookArgs) (adewire.PlaybookEntry, error) {
	return b.playbookEntry(b.deps.Workflows.Playbooks().Import(args.Path))
}

// NewPlaybook creates a playbook from the template, named args.Name.
func (b *TaskBoard) NewPlaybook(_ context.Context, args adewire.NewPlaybookArgs) (adewire.PlaybookEntry, error) {
	return b.playbookEntry(b.deps.Workflows.Playbooks().New(args.Name))
}

// Start begins the workflows folder watch and the watched repo folders; Close stops it.
func (b *TaskBoard) Start() {
	b.startOnce.Do(func() {
		if b.deps.Workflows != nil {
			b.settleNames()
			if err := b.deps.Workflows.WriteDocs(); err != nil {
				slog.Warn("ade workflows: write AGENTS.md", "scope", "ade", "err", err)
			}
			stop, err := b.deps.Workflows.Watch(b.workflowsFileChanged)
			if err != nil {
				slog.Warn("ade workflows: watch", "scope", "ade", "err", err)
			} else {
				b.folderWMu.Lock()
				b.stopFlowW = stop
				b.folderWMu.Unlock()
			}
		}
		b.goTracked(b.startDetails)
		b.updates.start()
		b.goTracked(func() { b.RunAllEnvScripts(b.ctx) })
		folders, err := b.deps.RepoConfig.Folders()
		if err != nil {
			slog.Warn("ade folders: list", "scope", "ade", "err", err)
			return
		}
		for _, f := range folders {
			if f.Watch {
				b.startFolderWatch(f.Path)
			}
		}
	})
}

func (b *TaskBoard) stopWatchers() {
	b.folderWMu.Lock()
	stopFlow := b.stopFlowW
	b.stopFlowW = nil
	watchers := b.folderW
	b.folderW = map[string]*folderWatcher{}
	b.folderWMu.Unlock()
	if stopFlow != nil {
		stopFlow()
	}
	for _, w := range watchers {
		w.stop()
	}
}

// settleNames finishes a crash-interrupted rename, then runs the one-time names migration.
func (b *TaskBoard) settleNames() {
	b.deps.Workflows.RecoverRename(nil)
	err := b.deps.Workflows.MigrateNames(adeflow.MigrateOptions{
		Marker: b.deps.NamesMarker, BackupDir: b.deps.BackupDir, Keep: b.deps.KeepStem, Now: b.deps.Now,
	})
	if err != nil {
		slog.Warn("ade names migration", "scope", "ade", "err", err)
	}
}
