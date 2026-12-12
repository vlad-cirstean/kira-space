package ade

import (
	"fmt"
	"log/slog"
	"path/filepath"
	"slices"
	"strings"

	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/harness"
)

// Grants an agent its task's file folder: --add-dir, a sandbox write allow, and deny rules on
// Kira-owned files; nothing else under the tasks root.

// kiraOwnedFiles are the task folder files only Kira writes; submit undoes edits to them.
var kiraOwnedFiles = []string{"README.md", "task.yaml", "state.yaml"}

// filesDir is the task's file folder, created; "" means no files root. A host task's is the path
// in its host, which its store creates on first write.
func (b *TaskBoard) filesDir(taskID string) (string, error) {
	if b.deps.FilesDir == "" {
		return "", nil
	}
	if host, err := b.hostOfTask(taskID); err != nil {
		return "", err
	} else if host != "" {
		if b.deps.Hosts == nil {
			return "", invalid("Docker hosts are not available")
		}
		return b.deps.Hosts.TaskRoot(taskID), nil
	}
	dir := filepath.Join(b.deps.FilesDir, pathSegment(taskID))
	if err := fileservice.HostPrivate().MkdirAll(dir); err != nil {
		return "", fmt.Errorf("create task files folder: %w", err)
	}
	return dir, nil
}

// childFolders are an orchestrator's existing children's folders; fixed at launch, later children
// come with the next launch.
func (b *TaskBoard) childFolders(taskID string) []string {
	if b.deps.Tasks == nil || !b.isOrchestrator(taskID) {
		return nil
	}
	children, _, err := b.deps.Tasks.ChildTasks(taskID, "all", maxChildTasks)
	if err != nil {
		slog.Warn("ade: list children for the task folder grant", "scope", "ade", "task", taskID, "err", err)
		return nil
	}
	var dirs []string
	for _, c := range children {
		if c.HostID != "" {
			continue // the folder is in its host: a path this machine's agent cannot use
		}
		if dir, err := b.filesDir(c.ID); err == nil && dir != "" {
			dirs = append(dirs, dir)
		}
	}
	return dirs
}

func taskFolderDenyFiles(dir string) []string {
	out := make([]string, len(kiraOwnedFiles))
	for i, f := range kiraOwnedFiles {
		out[i] = filepath.Join(dir, f)
	}
	return out
}

// taskFolderDenies back the sandbox on a host without Seatbelt; Claude's absolute-path form is
// "//<abs>"; Submit restores what a rule misses.
func taskFolderDenies(dirs ...string) []string {
	out := make([]string, 0, 2*len(kiraOwnedFiles)*len(dirs))
	for _, dir := range dirs {
		for _, f := range taskFolderDenyFiles(dir) {
			out = append(out, "Edit(/"+filepath.ToSlash(f)+")", "Write(/"+filepath.ToSlash(f)+")")
		}
	}
	return out
}

// taskFolderAllows let a headless run write its draft and files with no prompt; Kira-owned denies
// win.
func taskFolderAllows(dir string) []string {
	g := "/" + filepath.ToSlash(dir) + "/**"
	return []string{"Edit(" + g + ")", "Write(" + g + ")"}
}

func (b *TaskBoard) withTaskFolder(spec harness.HeadlessSpec, taskID string) (harness.HeadlessSpec, error) {
	note, err := b.hostOpsNote(taskID)
	if err != nil {
		return spec, err
	}
	if note != "" {
		spec.Prompt = strings.TrimRight(spec.Prompt, "\n") + "\n\n" + note
	}
	denies, err := b.bashGitDenies(taskID)
	if err != nil {
		return spec, err
	}
	spec.DisallowedTools = appendMissing(slices.Clone(spec.DisallowedTools), denies...)
	dir, err := b.filesDir(taskID)
	if err != nil || dir == "" {
		return spec, err
	}
	if err := b.makeHandovers(taskID, dir); err != nil {
		return spec, err
	}
	b.writeStateNow(taskID)
	children := b.childFolders(taskID)
	spec.AddDirs = appendMissing(slices.Clone(spec.AddDirs), append([]string{dir}, children...)...)
	spec.AllowedTools = appendMissing(slices.Clone(spec.AllowedTools), taskFolderAllows(dir)...)
	spec.DisallowedTools = appendMissing(slices.Clone(spec.DisallowedTools), taskFolderDenies(append([]string{dir}, children...)...)...)
	return spec, nil
}

// bashGitDenies are the Bash git rules of a local Space task; a Docker host task keeps plain Bash
// git, its credentials never reach the host.
func (b *TaskBoard) bashGitDenies(taskID string) ([]string, error) {
	host, err := b.hostOfTask(taskID)
	if err != nil || host != "" {
		return nil, err
	}
	return harness.GitBookkeepingDenies(), nil
}

func (b *TaskBoard) withTaskFolderArgs(pa *PrepareArgs, taskID string) error {
	denies, err := b.bashGitDenies(taskID)
	if err != nil {
		return err
	}
	pa.DisallowedTools = appendMissing(slices.Clone(pa.DisallowedTools), denies...)
	if pa.Resume == "" && pa.Resumes == "" && pa.Message != "" {
		note, err := b.hostOpsNote(taskID)
		if err != nil {
			return err
		}
		if note != "" {
			pa.Message = strings.TrimRight(pa.Message, "\n") + "\n\n" + note
		}
	}
	dir, err := b.filesDir(taskID)
	if err != nil || dir == "" {
		return err
	}
	if err := b.makeHandovers(taskID, dir); err != nil {
		return err
	}
	b.writeStateNow(taskID)
	children := b.childFolders(taskID)
	pa.AddDirs = appendMissing(slices.Clone(pa.AddDirs), append([]string{dir}, children...)...)
	pa.DisallowedTools = appendMissing(slices.Clone(pa.DisallowedTools), taskFolderDenies(append([]string{dir}, children...)...)...)
	return nil
}

// makeHandovers creates the task's handovers folder here; a host task's folder is made by the
// agent's own first write there.
func (b *TaskBoard) makeHandovers(taskID, dir string) error {
	if host, err := b.hostOfTask(taskID); err != nil || host != "" {
		return err
	}
	if err := fileservice.HostPrivate().MkdirAll(filepath.Join(dir, "handovers")); err != nil {
		return fmt.Errorf("create handovers folder: %w", err)
	}
	return nil
}

func appendMissing(dst []string, add ...string) []string {
	for _, s := range add {
		if !slices.Contains(dst, s) {
			dst = append(dst, s)
		}
	}
	return dst
}
