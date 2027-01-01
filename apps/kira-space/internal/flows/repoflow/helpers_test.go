package repoflow_test

import (
	"context"
	"errors"
	"os"
	"path/filepath"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

var ctx = context.Background()

// newApp is wireapp.New with the app's environment also set in the test process, so the test's own
// git commands read the app's git config and not the machine's: commit ids stay those of the
// contracts.
func newApp(t *testing.T, opts ...wireapp.Opt) *wireapp.App {
	t.Helper()
	app := wireapp.New(t, opts...)
	for name, value := range app.Env() {
		t.Setenv(name, value)
	}
	return app
}

// importVia imports dir as the ADE Repositories page does: scripted folder picker, then ImportRepo.
func importVia(t *testing.T, app *wireapp.App, dir string) model.CodeRepo {
	t.Helper()
	app.Dialogs.AnswerDirectory(dir)
	pick, err := app.W.Files.ChooseFolder(bridge.FilesChooseFolderArgs{Title: "Add repository"})
	if err != nil || pick.Canceled || pick.Path == nil {
		t.Fatalf("ChooseFolder = %+v, %v", pick, err)
	}
	rec, err := app.W.CodeWorkspace.ImportRepo(ctx, bridge.CodeWorkspaceImportArgs{Path: *pick.Path})
	if err != nil {
		t.Fatalf("ImportRepo %s: %v", dir, err)
	}
	return rec
}

func errCode(err error) string {
	var e *ipcerr.Error
	if errors.As(err, &e) {
		return e.Code
	}
	return ""
}

func real(t *testing.T, p string) string {
	t.Helper()
	r, err := filepath.EvalSymlinks(p)
	if err != nil {
		t.Fatal(err)
	}
	return r
}

func idArgs(id string) bridge.CodeWorkspaceIDArgs { return bridge.CodeWorkspaceIDArgs{ID: id} }

func waitFor(t *testing.T, d time.Duration, cond func() bool) {
	t.Helper()
	deadline := time.Now().Add(d)
	for time.Now().Before(deadline) {
		if cond() {
			return
		}
		time.Sleep(10 * time.Millisecond)
	}
	t.Fatalf("condition not met within %s", d)
}

func mustWrite(t *testing.T, path string, data []byte) {
	t.Helper()
	if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(path, data, 0o644); err != nil {
		t.Fatal(err)
	}
}

// field is the value at path inside a decoded JSON document: a string keys an object, an int
// indexes a list. A missing step gives nil.
func field(v any, path ...any) any {
	for _, step := range path {
		switch k := step.(type) {
		case string:
			object, _ := v.(map[string]any)
			v = object[k]
		case int:
			list, _ := v.([]any)
			if k >= len(list) {
				return nil
			}
			v = list[k]
		}
	}
	return v
}

// items counts the entries of the list at path.
func items(v any, path ...any) int {
	list, _ := field(v, path...).([]any)
	return len(list)
}
