package ade

import (
	"fmt"
	"log/slog"
	"path/filepath"
	"slices"
	"strings"

	"github.com/kirathecat/kira-studio/internal/fileservice"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/taskfiles"
)

// Grants an agent its task's file folder: --add-dir and a sandbox write allow; nothing else under
// the tasks root. The files only Kira writes are denied to the built-in edit tools.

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

// childFolders are the task's existing children's folders. A launch grants those it finds; a child
// created later is allowed per read by OnReadRequest.
func (b *TaskBoard) childFolders(taskID string) []string {
	if b.deps.Tasks == nil {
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

// OnReadRequest allows the task's own orchestrator to read inside a child's folder. A path that
// does not resolve, has a parent segment or leaves the folder through a link is not allowed.
func (b *TaskBoard) OnReadRequest(recordID, path string) bool {
	if b.deps.Sessions == nil || slices.Contains(strings.Split(filepath.ToSlash(path), "/"), "..") {
		return false
	}
	rec, err := b.deps.Sessions.Get(recordID)
	if err != nil || rec == nil || rec.TaskID == "" || !orchestratorSession(*rec) {
		return false
	}
	// A host session names paths in its host: this machine's folders say nothing about them.
	if host, err := b.hostOfTask(rec.TaskID); err != nil || host != "" {
		return false
	}
	real, err := fileservice.Host().Resolve(path)
	if err != nil {
		return false
	}
	return slices.ContainsFunc(b.childFolders(rec.TaskID), func(dir string) bool { return inOwnFolder(real, dir) })
}

// inOwnFolder reports a resolved path below dir, with dir's last segment taken as it is: a child
// folder replaced by a link grants nothing. A link swapped in after this check is still followed,
// which a hook answer cannot close: it allows the path as asked.
func inOwnFolder(real, dir string) bool {
	rel, err := filepath.Rel(resolvedFolder(dir), real)
	return err == nil && rel != ".." && !strings.HasPrefix(rel, ".."+string(filepath.Separator))
}

// resolvedFolder is dir with its parents' symlinks resolved and its last segment as it is: a task
// folder replaced by a link is never named by its target.
func resolvedFolder(dir string) string {
	return filepath.Join(evalDir(filepath.Dir(dir)), filepath.Base(dir))
}

// folderSpellings are dir as Kira joins it and as the folder's own details name it; an agent may
// be given either, and a rule matches only the spelling it lists.
func folderSpellings(dir string) []string {
	return appendMissing([]string{dir}, resolvedFolder(dir))
}

func taskFolderDenyFiles(dir string) []string {
	out := make([]string, len(taskfiles.ReadOnlyFiles))
	for i, f := range taskfiles.ReadOnlyFiles {
		out[i] = filepath.Join(dir, f)
	}
	return out
}

// editRules are the built-in edit tools' rules on one path pattern, for an allow or a deny list.
func editRules(pattern string) []string {
	return []string{"Edit(" + pattern + ")", "Write(" + pattern + ")"}
}

// taskFolderAllows let a run write its draft and files with no prompt.
func taskFolderAllows(dir string) []string {
	dirs := folderSpellings(dir)
	out := make([]string, 0, 2*len(dirs))
	for _, d := range dirs {
		out = append(out, editRules("/"+filepath.ToSlash(d)+"/**")...)
	}
	return out
}

// taskFolderDenies keep the built-in edit tools off the files Kira writes in each folder.
func taskFolderDenies(dirs []string) []string {
	out := make([]string, 0, 2*len(dirs)*len(taskfiles.ReadOnlyFiles))
	for _, dir := range dirs {
		for _, d := range folderSpellings(dir) {
			for _, f := range taskFolderDenyFiles(d) {
				out = append(out, editRules("/"+filepath.ToSlash(f))...)
			}
		}
	}
	return out
}

func (b *TaskBoard) withTaskFolderArgs(pa *PrepareArgs, taskID string) error {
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
	b.writeStateNow(taskID, false)
	children := b.childFolders(taskID)
	pa.AddDirs = slices.Clone(pa.AddDirs)
	for _, d := range append([]string{dir}, children...) {
		pa.AddDirs = appendMissing(pa.AddDirs, folderSpellings(d)...)
	}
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
