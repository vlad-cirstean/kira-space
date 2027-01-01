package wireapp_test

import (
	"context"
	"database/sql"
	"encoding/json"
	"errors"
	"io/fs"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"
	"time"

	"go.yaml.in/yaml/v3"
	_ "modernc.org/sqlite"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/connections"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/gitrpc"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/hostcall"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/shell"
	"github.com/kirathecat/kira-studio/internal/appevent"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/testx"
)

const hotkey = "CmdOrCtrl+Shift+K"

// call runs method with one argument (nil: none) and decodes the answer.
func call[T any](t testing.TB, app *wireapp.App, method string, arg any) T {
	t.Helper()
	var args []any
	if arg != nil {
		args = []any{arg}
	}
	var out T
	var raw json.RawMessage
	err := app.Call(context.Background(), method, args, &raw)
	if err == nil {
		// Decoded loosely: these types name only the fields a test reads.
		err = json.Unmarshal(raw, &out)
	}
	if err != nil {
		t.Fatalf("%s: %v", method, err)
	}
	return out
}

type obj = map[string]any

type folder struct {
	Canceled bool    `json:"canceled"`
	Path     *string `json:"path"`
}

func TestShellSeams(t *testing.T) {
	app := wireapp.New(t)

	app.Dialogs.AnswerDirectory(app.Work)
	got, err := app.W.Files.ChooseFolder(bridge.FilesChooseFolderArgs{Title: "Pick"})
	if err != nil || got.Path == nil || *got.Path != app.Work || app.Dialogs.Directory[0].Title != "Pick" {
		t.Fatalf("folder dialog: %+v %v, asked %+v", got, err, app.Dialogs.Directory)
	}
	if got, err := app.W.Files.ChooseFolder(bridge.FilesChooseFolderArgs{}); err != nil || !got.Canceled {
		t.Fatalf("an unanswered dialog is not a cancel: %+v %v", got, err)
	}

	var ie *ipcerr.Error
	err = app.W.Link.OpenExternal(bridge.LinkOpenExternalArgs{URL: "ftp://x"})
	if !errors.As(err, &ie) || ie.Code == "" {
		t.Fatalf("bad URL: %v", err)
	}
	if err := app.W.Link.OpenExternal(bridge.LinkOpenExternalArgs{URL: "https://example.com/"}); err != nil {
		t.Fatal(err)
	}
	if got := app.Browser.Opened(); !slices.Equal(got, []string{"https://example.com/"}) {
		t.Fatalf("browser: %v", got)
	}

	if err := app.W.AgentNotifySvc.SendTest(); err != nil {
		t.Fatal(err)
	}
	testx.WaitUntil(t, 10*time.Second, func() bool { return len(app.Notifications.Shown()) == 1 })

	app.Clipboard.SetText("remember the milk")
	app.Shortcuts.Fire(t, hotkey)
	testx.WaitUntil(t, 10*time.Second, func() bool { return len(app.WindowMgr.Log().OpenedPopups) == 1 })
	if app.Clipboard.Reads() == 0 {
		t.Fatal("the hotkey did not read the clipboard")
	}

	mark := app.Events.Mark()
	off := false
	if _, err := app.W.Settings.Set(bridge.SettingsSetArgs{
		Patch: model.SettingsPatch{Capture: &model.CapturePatch{Enabled: &off}},
	}); err != nil {
		t.Fatal(err)
	}
	ev := app.Events.WaitAfter(t, mark, appevent.ChannelSettingsChanged, nil, 10*time.Second)
	var settings model.Settings
	ev.Decode(t, &settings)
	if settings.Capture.Enabled {
		t.Fatalf("event payload: %+v", ev.Data)
	}
	testx.WaitUntil(t, 10*time.Second, func() bool { return len(app.Shortcuts.Registered()) == 0 })

	windows := len(app.WindowMgr.Keys())
	if err := app.W.WindowsSvc.OpenNew(); err != nil {
		t.Fatal(err)
	}
	if len(app.WindowMgr.Keys()) != windows+1 {
		t.Fatalf("windows: %v", app.WindowMgr.Keys())
	}
	opened := app.WindowMgr.Opened[len(app.WindowMgr.Opened)-1].Key
	if action := app.WindowMgr.Close(t, opened); action != hostcall.CloseClose || app.WindowMgr.Live(opened) {
		t.Fatalf("close: %s, windows %v", action, app.WindowMgr.Keys())
	}
	app.Os(t, hostcall.OsEvent{Event: hostcall.OsReopen})
}

// The git graph stream and the engine stream carry a repository and a table of a real backend.
func TestStreams(t *testing.T) {
	app := wireapp.New(t)
	repo := app.NewRepo("proj")
	repo.Commit("first", map[string]string{"a.txt": "a\n"})
	imported, err := app.W.CodeWorkspace.ImportRepo(context.Background(), bridge.CodeWorkspaceImportArgs{Path: repo.Dir})
	if err != nil || imported.ID == "" {
		t.Fatalf("import: %+v %v", imported, err)
	}

	gs := app.OpenGitStream()
	var open gitrpc.RepoOpenResult
	gs.MustRequest("repo.open", gitrpc.RepoOpenParams{Path: repo.Dir}, &open)
	if open.Kind != "ok" || open.Repo == nil {
		t.Fatalf("repo.open = %+v", open)
	}
	var subjects []string
	for _, c := range gs.Stream("graph.stream", map[string]any{"repoId": open.Repo.RepoID}, 1).Drain() {
		_, rows := c.Graph(t)
		for _, r := range rows {
			subjects = append(subjects, r.Subject)
		}
	}
	if !slices.Equal(subjects, []string{"first"}) {
		t.Fatalf("graph: %v", subjects)
	}

	file := filepath.Join(app.Work, "fixture.db")
	db, err := sql.Open("sqlite", file)
	if err != nil {
		t.Fatal(err)
	}
	for _, stmt := range []string{"create table t (id integer primary key, v text)", "insert into t values (1, 'ada')"} {
		if _, err := db.Exec(stmt); err != nil {
			t.Fatal(err)
		}
	}
	if err := db.Close(); err != nil {
		t.Fatal(err)
	}
	conn, err := app.W.Connections.Create(connections.Input{ConnectionFields: model.ConnectionFields{
		Name: "fixture", Kind: "sqlite", Color: "blue", Mode: "fields", Database: &file,
		Options: map[string]any{}, McpReadMode: "deny", McpWriteMode: "deny", McpDdlMode: "deny",
	}})
	if err != nil {
		t.Fatal(err)
	}
	if _, err := app.W.Connections.Connect(bridge.ConnectionsIDArgs{ID: conn.ID}); err != nil {
		t.Fatal(err)
	}
	pages, err := app.DataStream(t).Execute(conn.ID, "", "select id, v from t")
	if err != nil || len(pages) != 1 || pages[0].RowCount != 1 || pages[0].Rows[0][1] != "ada" {
		t.Fatalf("execute: %+v %v", pages, err)
	}
}

type task struct {
	ID string `json:"id"`
}

func createTask(app *wireapp.App, title string) (string, error) {
	var raw json.RawMessage
	err := app.Call(context.Background(), "AdeTaskService.CreateTask",
		[]any{obj{"title": title, "hostUrl": "", "notes": "", "codeRepoIds": []string{}}}, &raw)
	var made task
	if err == nil {
		err = json.Unmarshal(raw, &made)
	}
	return made.ID, err
}

func taskIDs(t testing.TB, app *wireapp.App) []string {
	t.Helper()
	board := call[struct {
		Tasks []task `json:"tasks"`
	}](t, app, "AdeTaskService.Board", nil)
	ids := make([]string, len(board.Tasks))
	for i, v := range board.Tasks {
		ids[i] = v.ID
	}
	return ids
}

func TestKillDuringWrites(t *testing.T) {
	app := wireapp.New(t)
	_, stateTask, _ := startTask(t, app)

	// The writer owns these until it ends.
	var answered, scripts []string
	var stopped error
	enough, ended := make(chan struct{}), make(chan struct{})
	go func() {
		defer close(ended)
		for i := 0; ; i++ {
			id, err := createTask(app, "task "+string(rune('a'+i%26)))
			if err != nil {
				stopped = err
				return
			}
			answered = append(answered, id)
			var raw json.RawMessage
			var script task
			err = app.Call(context.Background(), "CustomScriptsService.Create", []any{obj{"fields": obj{
				"name": "script", "command": "echo hi", "kind": "script", "params": []any{},
				"dirMode": "fixed", "workingDir": "/tmp", "color": "blue",
			}, "secretValues": obj{}}}, &raw)
			if err == nil {
				err = json.Unmarshal(raw, &script)
			}
			if err != nil {
				stopped = err
				return
			}
			scripts = append(scripts, script.ID)
			// Each title renders the task's state.yaml anew.
			err = app.Call(context.Background(), "AdeTaskService.UpdateTask",
				[]any{obj{"taskId": stateTask, "patch": obj{"title": "title " + script.ID}}}, nil)
			if err != nil {
				stopped = err
				return
			}
			if i == 4 {
				close(enough)
			}
		}
	}()
	select {
	case <-enough:
	case <-ended:
		t.Fatalf("the writes stopped before the kill: %v", stopped)
	}
	app.Kill(t)
	<-ended
	if err := app.Call(context.Background(), "SettingsService.GetAll", nil, nil); !errors.Is(err, wireapp.ErrNoBackend) {
		t.Fatalf("call with no backend: %v", err)
	}
	app.Revive()

	app.ReadDB(func(db *sql.DB) {
		var check string
		if err := db.QueryRow("PRAGMA integrity_check").Scan(&check); err != nil || check != "ok" {
			t.Fatalf("integrity_check: %q %v", check, err)
		}
	})
	ids := taskIDs(t, app)
	for _, id := range answered {
		if !slices.Contains(ids, id) {
			t.Fatalf("answered task %s is lost", id)
		}
	}
	listed := call[json.RawMessage](t, app, "CustomScriptsService.List", nil)
	for _, id := range scripts {
		if !strings.Contains(string(listed), id) {
			t.Fatalf("answered script %s is lost: %s", id, listed)
		}
	}
	// Every file Kira writes is whole: the old content or the new one.
	whole, state := 0, 0
	err := filepath.WalkDir(app.SpaceHome, func(p string, d fs.DirEntry, err error) error {
		if err != nil || d.IsDir() || filepath.Ext(p) != ".yaml" {
			return err
		}
		b, err := os.ReadFile(p)
		if err != nil {
			return err
		}
		var doc map[string]any
		if err := yaml.Unmarshal(b, &doc); err != nil || len(doc) == 0 || b[len(b)-1] != '\n' {
			t.Errorf("%s is partial: %v\n%s", p, err, b)
		}
		whole++
		if d.Name() == "state.yaml" {
			state++
		}
		return nil
	})
	if err != nil || whole == state || state == 0 {
		t.Fatalf("yaml files: %d, of them state.yaml: %d, %v", whole, state, err)
	}
}

type adHoc struct {
	TerminalID string `json:"terminalId"`
	Cwd        string `json:"cwd"`
	Command    string `json:"command"`
}

// startTask makes a task with a branch in a new repository and starts an agent run on it, which
// writes the task's state.yaml.
func startTask(t *testing.T, app *wireapp.App) (*rig.Repo, string, adHoc) {
	t.Helper()
	repo := app.NewRepo("proj")
	repo.Commit("first", map[string]string{"a.txt": "a\n"})
	imported := call[task](t, app, "CodeWorkspaceService.ImportRepo", obj{"path": repo.Dir})
	made := call[task](t, app, "AdeTaskService.CreateTask",
		obj{"title": "work", "hostUrl": "", "notes": "", "codeRepoIds": []string{imported.ID}})
	board := call[struct {
		Branches []struct {
			ID     string `json:"id"`
			TaskID string `json:"taskId"`
		} `json:"branches"`
	}](t, app, "AdeTaskService.Board", nil)
	branch := ""
	for _, b := range board.Branches {
		if b.TaskID == made.ID {
			branch = b.ID
		}
	}
	named := call[task](t, app, "AdeTaskService.SetTaskBranch", obj{"branchId": branch, "name": "work"})
	return repo, made.ID, call[adHoc](t, app, "AdeTaskService.StartAdHoc", obj{"branchId": named.ID})
}

func TestKillWithSessions(t *testing.T) {
	app := wireapp.New(t)
	repo, taskID, launch := startTask(t, app)

	window := app.WindowMgr.Keys()[0]
	open := func(id, cwd, command, kind string) {
		call[any](t, app, "TerminalService.Open", obj{
			"terminalId": id, "cwd": cwd, "cols": 80, "rows": 24, "windowKey": window,
			"command": command, "launchKind": kind, "scriptId": "", "scriptLaunchToken": "",
		})
	}
	open("plain", repo.Dir, "", "")
	open(launch.TerminalID, launch.Cwd, launch.Command, "agent")
	sessions := func() int {
		return len(call[struct {
			Sessions []json.RawMessage `json:"sessions"`
		}](t, app, "TerminalService.AgentSessions", nil).Sessions)
	}
	if sessions() != 1 {
		t.Fatalf("agent sessions: %d", sessions())
	}
	windows := len(app.WindowMgr.Opened)

	app.Kill(t)
	app.Revive()

	// The window is the one the shell kept, reported again; no second one opens.
	if len(app.WindowMgr.Opened) != windows || !slices.Equal(app.WindowMgr.Keys(), []string{window}) {
		t.Fatalf("windows after revive: %v, %d opened", app.WindowMgr.Keys(), len(app.WindowMgr.Opened))
	}
	// Without a runner the sessions died with the backend: none is listed, and the tab the window
	// kept can start again.
	if sessions() != 0 {
		t.Fatalf("agent sessions after revive: %d", sessions())
	}
	if ids := taskIDs(t, app); !slices.Contains(ids, taskID) {
		t.Fatalf("task lost: %v", ids)
	}
	open("plain", repo.Dir, "", "")
}

func TestRestartKeepsData(t *testing.T) {
	app := wireapp.New(t)
	id, err := createTask(app, "kept")
	if err != nil {
		t.Fatal(err)
	}
	call[any](t, app, "SettingsService.Set", obj{"patch": obj{"capture": obj{"enabled": false}}})
	app.RestartAfter(func(db *sql.DB) {
		var n int
		if err := db.QueryRow("SELECT count(*) FROM sqlite_master").Scan(&n); err != nil || n == 0 {
			t.Fatalf("closed database: %d %v", n, err)
		}
	})
	mark := app.Events.Mark()
	if ids := taskIDs(t, app); !slices.Contains(ids, id) {
		t.Fatalf("task lost over the restart: %v", ids)
	}
	if got := app.Events.Since(mark, appevent.ChannelSettingsChanged); len(got) != 0 {
		t.Fatalf("events of the first run: %v", got)
	}
	if len(app.Shortcuts.Registered()) != 0 {
		t.Fatalf("the hotkey is registered though off: %v", app.Shortcuts.Registered())
	}
	call[any](t, app, "SettingsService.Set", obj{"patch": obj{"capture": obj{"enabled": true}}})
	app.Events.WaitAfter(t, mark, appevent.ChannelSettingsChanged, nil, 10*time.Second)
}

func TestOpenWindowAndVanish(t *testing.T) {
	app := wireapp.New(t)
	key := app.OpenWindow(t)
	if key == app.FirstWindow() || !slices.Contains(app.WindowMgr.Keys(), key) {
		t.Fatalf("keys = %v, opened %q, first %q", app.WindowMgr.Keys(), key, app.FirstWindow())
	}
	app.WindowMgr.Vanish(t, key)
	if slices.Contains(app.WindowMgr.Keys(), key) {
		t.Fatalf("keys = %v, still has %q", app.WindowMgr.Keys(), key)
	}
	testx.WaitUntil(t, 10*time.Second, func() (gone bool) {
		app.ReadDB(func(db *sql.DB) {
			var n int
			err := db.QueryRow("SELECT count(*) FROM windows WHERE key = ?", key).Scan(&n)
			gone = err == nil && n == 0
		})
		return gone
	})
}

func TestUpdateBootsNewRunnerVersion(t *testing.T) {
	app := wireapp.New(t, wireapp.WithRunner())
	old := app.RunnerDir()
	app.Update(t, "9.9.9")
	if app.RunnerDir() == old {
		t.Fatalf("runner dir unchanged: %s", old)
	}
	testx.WaitUntil(t, 30*time.Second, func() bool {
		_, err := os.Stat(app.RunnerDir())
		return err == nil
	})
}

// A cancelled quit leaves a later crash unasked for, so it still fails the test.
func TestCancelQuitExpectsNoExit(t *testing.T) {
	app := wireapp.New(t)
	app.Scenario(sleeper())
	repo := app.NewRepo("api")
	repo.Commit("init", map[string]string{"a.txt": "a\n"})
	rec := must[model.CodeRepo](t)(app.W.CodeWorkspace.ImportRepo(ctx, bridge.CodeWorkspaceImportArgs{Path: repo.Dir}))
	app.StartAgent(t, "Fix login", rec.ID, "feat/quit")

	app.RequestQuit(t)
	testx.WaitUntil(t, effectWait, func() bool {
		return must[shell.QuitStatus](t)(app.W.Lifecycle.QuitStatus()).Asking
	})
	if !wireapp.ExitExpected(app) {
		t.Fatal("a pending quit does not expect the exit")
	}
	app.W.Lifecycle.CancelQuit()
	if wireapp.ExitExpected(app) {
		t.Fatal("a cancelled quit still expects the exit")
	}
}
