// v0.5 minor bump: drop this file.

package ade

import (
	"os"
	"path/filepath"
	"slices"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/taskfiles"
)

// Indexed task.yaml copies go, for archived tasks too; a file without a row stays, and a stopped
// host keeps its row and is not started.
func TestDropTaskYAML(t *testing.T) {
	h, statePath := stateBoard(t)
	b := h.board
	root := filepath.Dir(filepath.Dir(statePath))
	hostDir := filepath.Join(t.TempDir(), "t4")
	host := &stoppedHost{dir: hostDir}
	b.deps.Hosts = host
	h.addTask("t2", model.AdeTaskKindTask)
	h.addTask("t3", model.AdeTaskKindTask)
	if _, err := h.repos.AdeTasks.DB.Exec(`INSERT INTO hosts (id, name, kind, image, created_at, updated_at) VALUES ('h1', 'h1', 'docker', '{}', 0, 0)`); err != nil {
		t.Fatal(err)
	}
	if _, err := h.repos.AdeTasks.CreateTask(model.AdeTask{ID: "t4", Kind: model.AdeTaskKindTask, Title: "t4", HostID: "h1", CreatedAt: 1}, nil, nil, nil); err != nil {
		t.Fatal(err)
	}
	file := func(dir string) string {
		t.Helper()
		if err := os.MkdirAll(dir, 0o755); err != nil {
			t.Fatal(err)
		}
		path := filepath.Join(dir, "task.yaml")
		if err := os.WriteFile(path, []byte("id: x\n"), 0o644); err != nil {
			t.Fatal(err)
		}
		return path
	}
	live, archived, own := file(filepath.Join(root, "t1")), file(filepath.Join(root, "t2")), file(filepath.Join(root, "t3"))
	remote := file(hostDir)
	for _, id := range []string{"t1", "t2", "t4"} {
		err := b.files.idx.InTx(func(tx taskfiles.Tx) error {
			return tx.PutFile(model.TaskFile{TaskID: id, RelPath: "task.yaml", Kind: "task", Review: model.TaskFileAccepted})
		})
		if err != nil {
			t.Fatal(err)
		}
	}
	if err := h.repos.AdeTasks.ArchiveTask("t2", 5); err != nil {
		t.Fatal(err)
	}

	b.dropTaskYAML()

	for _, gone := range []string{live, archived} {
		if _, err := os.Stat(gone); !os.IsNotExist(err) {
			t.Fatalf("%s stat = %v, want it deleted", gone, err)
		}
	}
	for _, kept := range []string{own, remote} {
		if _, err := os.Stat(kept); err != nil {
			t.Fatalf("%s: %v, want it kept", kept, err)
		}
	}
	left, err := h.repos.TaskFiles.TasksWith("task.yaml")
	if err != nil || !slices.Equal(left, []string{"t4"}) {
		t.Fatalf("rows left = %v, %v, want the stopped host's", left, err)
	}

	host.started = true
	b.dropTaskYAML()
	if _, err := os.Stat(remote); !os.IsNotExist(err) {
		t.Fatalf("host copy stat = %v, want it deleted", err)
	}
}
