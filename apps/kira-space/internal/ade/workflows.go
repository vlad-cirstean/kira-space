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

func (b *TaskBoard) workflowUsage() (func(id string) int, error) {
	tasks, err := b.deps.Tasks.ListLive()
	if err != nil {
		return nil, err
	}
	used := make(map[string]int)
	for _, t := range tasks {
		if t.WorkflowID != "" {
			used[t.WorkflowID]++
		}
	}
	return func(id string) int { return used[id] }, nil
}

func (b *TaskBoard) withUsage(e adewire.WorkflowEntry) adewire.WorkflowEntry {
	if e.Workflow == nil {
		return e
	}
	if usedBy, err := b.workflowUsage(); err == nil {
		e.UsedBy = usedBy(e.Workflow.ID)
	}
	return e
}

func (b *TaskBoard) scheduleWorkflows() {
	b.invalidateBoard() // the board shows each task's live workflow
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

// stepsFileChanged re-reads both folders, since a step edit changes referencing workflows.
func (b *TaskBoard) stepsFileChanged() {
	b.deps.Workflows.Steps.List(nil)
	b.workflowsFileChanged()
}

// WorkflowYaml returns one workflow file's raw text.
func (b *TaskBoard) WorkflowYaml(_ context.Context, file string) (adewire.WorkflowYaml, error) {
	y, err := b.deps.Workflows.ReadYaml(file)
	return y, wfErr(err)
}

// ValidateWorkflowYaml parses text without touching disk.
func (b *TaskBoard) ValidateWorkflowYaml(_ context.Context, src string) adewire.WorkflowValidation {
	v := b.deps.Workflows.Validate(src)
	if step, param := b.workflowSecretParam(v.Workflow); param != "" {
		return adewire.WorkflowValidation{Error: &adewire.WorkflowError{Line: 1, Message: secretParamMsg(step, param)}}
	}
	return v
}

func secretParamMsg(step, param string) string {
	return fmt.Sprintf("step %q: %s is a secret param, save its value in the script, not in the workflow file", step, param)
}

// SaveWorkflow rewrites a file from the structured workflow; a rename updates tasks' workflow id,
// running tasks keep snapshots.
func (b *TaskBoard) SaveWorkflow(_ context.Context, args adewire.SaveWorkflowArgs) (adewire.WorkflowEntry, error) {
	if step, param := b.workflowSecretParam(&args.Workflow); param != "" {
		return adewire.WorkflowEntry{}, invalid("%s", secretParamMsg(step, param))
	}
	e, err := b.deps.Workflows.SaveRenaming(args.FileName, args.BaseHash, args.Workflow, b.keepStem(adeflow.WorkflowsFolder, args.FileName), b.deps.Tasks.RenameWorkflowID)
	if err != nil {
		return adewire.WorkflowEntry{}, wfErr(err)
	}
	b.scheduleWorkflows()
	return b.withUsage(e), nil
}

// SaveWorkflowYaml writes the text as given, valid or not.
func (b *TaskBoard) SaveWorkflowYaml(_ context.Context, args adewire.SaveWorkflowYamlArgs) (adewire.WorkflowEntry, error) {
	e, err := b.deps.Workflows.SaveYaml(args.FileName, args.BaseHash, args.Yaml)
	if err != nil {
		return adewire.WorkflowEntry{}, wfErr(err)
	}
	b.scheduleWorkflows()
	return b.withUsage(e), nil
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
		b.reconcileAllSoon()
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
			b.startStepLibrary()
		}
		if len(b.recoveredRebases) > 0 {
			recovered := b.recoveredRebases
			b.goTracked(func() { b.reverifyRecovered(recovered) })
		}
		b.goTracked(b.startDetails)
		b.updates.start()
		b.goTracked(b.launchAutomationHeld)
		b.goTracked(b.reopenHandoverPrompts)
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
	stopFlow, stopSteps := b.stopFlowW, b.stopStepsW
	b.stopFlowW, b.stopStepsW = nil, nil
	watchers := b.folderW
	b.folderW = map[string]*folderWatcher{}
	b.folderWMu.Unlock()
	if stopFlow != nil {
		stopFlow()
	}
	if stopSteps != nil {
		stopSteps()
	}
	for _, w := range watchers {
		w.stop()
	}
}

// keepStem: a shared-repo file keeps its stem on rename.
func (b *TaskBoard) keepStem(module, file string) bool {
	return b.deps.KeepStem != nil && b.deps.KeepStem(module, file)
}

// settleNames finishes a crash-interrupted rename, then runs the one-time names migration.
func (b *TaskBoard) settleNames() {
	var retarget func(oldID, newID string) error
	if b.deps.Tasks != nil {
		retarget = b.deps.Tasks.RenameWorkflowID
	}
	b.deps.Workflows.RecoverRename(retarget)
	err := b.deps.Workflows.MigrateNames(adeflow.MigrateOptions{
		Marker: b.deps.NamesMarker, BackupDir: b.deps.BackupDir, Keep: b.deps.KeepStem, Retarget: retarget, Now: b.deps.Now,
	})
	if err != nil {
		slog.Warn("ade names migration", "scope", "ade", "err", err)
	}
}
