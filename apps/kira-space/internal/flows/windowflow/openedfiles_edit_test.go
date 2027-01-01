package windowflow_test

import (
	"os"
	"path/filepath"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// TestOpenedFileEdit saves a loose file opened in the files window; the UI spec opened-file-edit
// asserts the same write from the same contract file.
func TestOpenedFileEdit(t *testing.T) {
	app := wireapp.New(t)
	notes := filepath.Join(app.Work, "notes")
	if err := os.MkdirAll(notes, 0o755); err != nil {
		t.Fatal(err)
	}
	put := func(name, text string) string {
		p := filepath.Join(notes, name)
		if err := os.WriteFile(p, []byte(text), 0o755); err != nil {
			t.Fatal(err)
		}
		return p
	}
	disk := func(p string) string {
		b, err := os.ReadFile(p)
		if err != nil {
			t.Fatal(err)
		}
		return string(b)
	}
	loose := put("b.json", "{\"k\": 1}\n")
	other := put("c.json", "{}\n")
	secret := put("secret.json", "{}\n")
	svc := app.W.OpenedFilesSvc
	openFiles(t, app, loose, other)
	key := waitKeyed(t, app, 1)[0]
	pendingFor(t, app, key)

	read, err := svc.Read(bridge.OpenedFilesReadArgs{Path: loose})
	if err != nil || read.Stat == nil {
		t.Fatalf("Read = %+v, %v", read, err)
	}
	app.Contract(t, "opened-file-edit", "OpenedFilesService.Read", read)

	t.Run("save writes disk and keeps the mode", func(t *testing.T) {
		args := bridge.OpenedFilesWriteArgs{Path: loose, Text: "{\"k\": 2}\n", BaseHash: read.Stat.Hash}
		app.Contract(t, "opened-file-edit", "args:OpenedFilesService.Write", args)
		res, err := svc.Write(args)
		if err != nil {
			t.Fatal(err)
		}
		if disk(loose) != args.Text {
			t.Fatalf("disk = %q", disk(loose))
		}
		if fi, _ := os.Stat(loose); fi.Mode().Perm() != 0o755 {
			t.Errorf("mode = %v, want 0755", fi.Mode().Perm())
		}
		app.Contract(t, "opened-file-edit", "OpenedFilesService.Write", res)
	})

	t.Run("conflict leaves disk untouched", func(t *testing.T) {
		got, _ := svc.Read(bridge.OpenedFilesReadArgs{Path: other})
		if err := os.WriteFile(other, []byte("{\"external\": true}\n"), 0o644); err != nil {
			t.Fatal(err)
		}
		_, err := svc.Write(bridge.OpenedFilesWriteArgs{Path: other, Text: "{\"mine\": 1}\n", BaseHash: got.Stat.Hash})
		e := testx.AsIpcErr(t, err)
		if e.Code != "E_CONFLICT" || disk(other) != "{\"external\": true}\n" {
			t.Fatalf("err = %v, disk = %q", err, disk(other))
		}
		app.Contract(t, "opened-file-edit", "OpenedFilesService.Write#conflict", map[string]any{"code": e.Code, "message": e.Message})
	})

	refused := func(t *testing.T, args bridge.OpenedFilesWriteArgs, code string) {
		t.Helper()
		_, err := svc.Write(args)
		e := testx.AsIpcErr(t, err)
		if e.Code != code {
			t.Fatalf("Write(%s) = %v, want %s", args.Path, err, code)
		}
	}

	t.Run("a path never opened is forbidden", func(t *testing.T) {
		refused(t, bridge.OpenedFilesWriteArgs{Path: secret, Text: "x", BaseHash: ""}, "E_FORBIDDEN")
		if disk(secret) != "{}\n" {
			t.Fatal("unopened file modified")
		}
	})

	t.Run("a leaf swapped for a symlink is refused", func(t *testing.T) {
		got, _ := svc.Read(bridge.OpenedFilesReadArgs{Path: loose})
		target := put("target.json", "{}\n")
		if err := os.Remove(loose); err != nil {
			t.Fatal(err)
		}
		if err := os.Symlink(target, loose); err != nil {
			t.Fatal(err)
		}
		refused(t, bridge.OpenedFilesWriteArgs{Path: loose, Text: "{\"k\": 3}\n", BaseHash: got.Stat.Hash}, "E_BAD_REQUEST")
		if disk(target) != "{}\n" {
			t.Fatal("symlink target modified")
		}
	})

	t.Run("NUL text is refused", func(t *testing.T) {
		got, _ := svc.Read(bridge.OpenedFilesReadArgs{Path: other})
		refused(t, bridge.OpenedFilesWriteArgs{Path: other, Text: "a\x00b", BaseHash: got.Stat.Hash}, "E_BAD_REQUEST")
	})

	t.Run("relative and unsupported paths are contract errors", func(t *testing.T) {
		refused(t, bridge.OpenedFilesWriteArgs{Path: "notes/b.json", Text: "x"}, "E_CONTRACT")
		refused(t, bridge.OpenedFilesWriteArgs{Path: filepath.Join(notes, "x.txt"), Text: "x"}, "E_CONTRACT")
	})

	t.Run("forgetting the window revokes saves", func(t *testing.T) {
		got, _ := svc.Read(bridge.OpenedFilesReadArgs{Path: other})
		app.WindowMgr.Close(t, key)
		refused(t, bridge.OpenedFilesWriteArgs{Path: other, Text: "{}\n", BaseHash: got.Stat.Hash}, "E_FORBIDDEN")
	})
}
