package wireapp_test

import (
	"context"
	"database/sql"
	"encoding/json"
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"runtime"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp/testopts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/appstorage"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/hostcall"
	"github.com/kirathecat/kira-studio/internal/flowtest"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// The backend reads the document from a later change on, so what each option writes is the
// contract with that reader.
func TestOptionsReachTheDocument(t *testing.T) {
	at := time.Date(2030, 1, 2, 3, 4, 5, 0, time.FixedZone("x", 3600))
	gate := t.TempDir()
	minGap := int64(9)
	app := wireapp.New(t,
		wireapp.WithGitGate(gate), wireapp.WithFakeDocker(), wireapp.WithoutGh(), wireapp.WithOpenCode(),
		wireapp.WithoutSecretStore(), wireapp.WithLoginShell(), wireapp.WithWayland(),
		wireapp.WithWindowFocus(), wireapp.WithFileHandlers(),
		wireapp.WithSessionRestoreWindow(time.Second), wireapp.WithTrackerGrace(2*time.Second),
		wireapp.WithSmartTimeout(3*time.Second), wireapp.WithScheduleTimeout(4*time.Second),
		wireapp.WithTaskRequestWait(5*time.Second), wireapp.WithApprovalTimeout(6*time.Second),
		wireapp.WithApprovalHeldCaps(7, 8), wireapp.WithDbMcpLimits("rows", "time"),
		wireapp.WithChangeRequestSync(testopts.CRSync{Enabled: true, MinGapMs: &minGap}),
		wireapp.WithDockerOptions(testopts.Docker{BootProbe: testopts.Host}),
		wireapp.WithSandbox(testopts.Sandbox{Enforced: true}),
		wireapp.WithClock(at), wireapp.WithTaskClock(at), wireapp.WithMobileClock(at),
		wireapp.WithProvider(testopts.ProviderFake), wireapp.WithAzure(), wireapp.WithGitHost("forge"),
		wireapp.WithRunner(), wireapp.WithHosts(), wireapp.WithUpdateChecker("1.0.0", "http://127.0.0.1:1/releases.json"),
		wireapp.WithOptions(func(d *testopts.Document) { d.Phone.Assets = "none" }),
	)
	read := func() testopts.Document {
		t.Helper()
		b, err := os.ReadFile(filepath.Join(app.Root, "options.json"))
		if err != nil {
			t.Fatal(err)
		}
		var d testopts.Document
		if err := json.Unmarshal(b, &d); err != nil {
			t.Fatal(err)
		}
		return d
	}
	d := read()
	l := d.Limits
	got := fmt.Sprint(d.Secrets, d.UserEnv, d.Wayland, d.HostSeams.WindowFocus, d.HostSeams.FileHandlers,
		*l.SessionRestoreWindowMs, *l.TrackerGraceMs, *l.SmartTimeoutMs, *l.ScheduleTimeoutMs,
		*l.TaskRequestWaitMs, *d.DbMcp.ApprovalTimeoutMs, *d.DbMcp.HeldPerResultBytes,
		*d.DbMcp.HeldTotalBytes, d.DbMcp.ExtraLimits, *d.ChangeRequests.Sync.MinGapMs, d.Docker.BootProbe,
		d.Sandbox.Enforced, d.Agents.Providers, d.CodeHosts.GitHub, d.CodeHosts.Azure, d.CodeHosts.Extra,
		d.Update.Running, d.Update.Server, d.Phone.Assets)
	want := fmt.Sprint(testopts.SecretsUnavailable, testopts.UserEnvLogin, true, true, true,
		1000, 2000, 3000, 4000, 5000, 6000, 7, 8, []string{"rows", "time"}, 9, testopts.Host,
		true, []string{testopts.ProviderFake}, testopts.Absent, testopts.Host, []string{"forge"},
		"1.0.0", "http://127.0.0.1:1/releases.json", "none")
	if got != want {
		t.Fatalf("document:\n got %s\nwant %s", got, want)
	}
	for _, c := range []*time.Time{d.Clocks.SchedulerStart, d.Clocks.TasksStart, d.Clocks.PhoneStart} {
		if c == nil || !c.Equal(at) || c.Location() != time.UTC {
			t.Fatalf("clock %v, want %v in UTC", c, at)
		}
	}
	if d.Runner.Source == "" || d.Runner.StandIn == nil || !strings.HasPrefix(d.Sandbox.Dir, app.Root) {
		t.Fatalf("runner %+v, sandbox %+v", d.Runner, d.Sandbox)
	}

	// The backend runs under all of them.
	call[any](t, app, "SettingsService.GetAll", nil)

	app.Unregister()
	app.Setenv("KIRA_FLOW_PROBE", "set")
	app.Restart()
	if p := read().Agents.Providers; len(p) != 0 {
		t.Fatalf("providers after Unregister: %v", p)
	}
	if runtime.GOOS == "linux" && !slices.ContainsFunc(backendEnvs(t, app), func(env string) bool {
		return strings.Contains(env, "KIRA_FLOW_PROBE=set\x00")
	}) {
		t.Fatal("Setenv did not reach the next start")
	}
}

// backendEnvs is the environment of each process running on app's home.
func backendEnvs(t *testing.T, app *wireapp.App) []string {
	t.Helper()
	files, err := filepath.Glob("/proc/[0-9]*/environ")
	if err != nil {
		t.Fatal(err)
	}
	var out []string
	for _, f := range files {
		if b, err := os.ReadFile(f); err == nil && strings.Contains(string(b), "KIRA_SPACE_HOME="+app.SpaceHome+"\x00") {
			out = append(out, string(b))
		}
	}
	return out
}

// A converted flow test: the same scenario and contract keys as the in-process one.
func TestHideRepoAgainstContract(t *testing.T) {
	app := wireapp.New(t)
	r := app.NewRepo("proj")
	r.Commit("init", map[string]string{"a.txt": "a\n"})
	type repo struct {
		ID     string `json:"id"`
		Hidden bool   `json:"hidden"`
	}
	rec := call[repo](t, app, "CodeWorkspaceService.ImportRepo", obj{"path": r.Dir})

	mark := app.Events.Mark()
	hidden := call[json.RawMessage](t, app, "CodeWorkspaceService.SetRepoHidden", obj{"id": rec.ID, "hidden": true})
	app.Contract(t, "repos-hidden", "CodeWorkspaceService.SetRepoHidden", hidden, flowtest.Mask("createdAt"))
	app.Events.WaitAfter(t, mark, "kira:adetask:repos", nil, 5*time.Second)

	app.Restart()
	if list := call[[]repo](t, app, "CodeWorkspaceService.ListRepos", nil); len(list) != 1 || !list[0].Hidden {
		t.Fatalf("after restart: %+v, want the flag kept", list)
	}
	var ie *ipcerr.Error
	err := app.Call(context.Background(), "CodeWorkspaceService.SetRepoHidden", []any{obj{"id": "gone", "hidden": true}}, nil)
	if !errors.As(err, &ie) || ie.Code != "E_NOT_FOUND" {
		t.Fatalf("unknown id: %v", err)
	}

	bare := app.NewBare("remote")
	history := app.NewHistory("long", rig.HistorySpec{Commits: 5, Branches: 1, MergeEvery: 0})
	for _, dir := range []string{bare.Dir, history.Dir, filepath.Dir(app.ConfigDir("x"))} {
		if !strings.HasPrefix(dir, app.Root) {
			t.Fatalf("%s is outside the home", dir)
		}
	}
}

// The second press of the hotkey replaces the open popup's item.
func TestShortcutAndItsEvent(t *testing.T) {
	app := wireapp.New(t)
	app.Scenario(fakeagent.Scenario{})
	press := func(text string) {
		app.Clipboard.SetText(text)
		app.Shortcuts.Fire(t, hotkey)
	}
	press("first thought")
	popups := app.WindowMgr.OpenedPopups
	if len(popups) != 1 {
		t.Fatalf("popups: %v", popups)
	}
	mark := app.Events.Mark()
	press("https://github.com/acme/api/pull/7")
	ev := app.Events.WaitAfter(t, mark, "kira:capture:item", nil, 10*time.Second)
	if ev.Window != popups[0] || !slices.Contains(app.WindowMgr.Focused, popups[0]) {
		t.Fatalf("event for %s, raised %v, popup %s", ev.Window, app.WindowMgr.Focused, popups[0])
	}
	app.ContractEvent(t, "capture", ev, flowtest.Mask("id"))
}

func TestWindowsAndQuit(t *testing.T) {
	app := wireapp.New(t, wireapp.WithHost(hostcall.DialogOpenDirectory, func(context.Context, json.RawMessage) (any, error) {
		return hostcall.PathResult{Path: "/from/option"}, nil
	}))
	choose := func() folder { return call[folder](t, app, "FilesService.ChooseFolder", obj{}) }
	if got := choose(); got.Path == nil || *got.Path != "/from/option" {
		t.Fatalf("WithHost: %+v", got)
	}
	app.Host(hostcall.DialogOpenDirectory, func(context.Context, json.RawMessage) (any, error) {
		return hostcall.PathResult{}, nil
	})
	if !choose().Canceled {
		t.Fatal("Host did not replace the handler")
	}

	first := app.WindowMgr.Keys()[0]
	call[any](t, app, "WindowsService.OpenNew", nil)
	second := app.WindowMgr.Opened[len(app.WindowMgr.Opened)-1].Key
	if !app.Focus.Focused(second) {
		t.Fatal("a new window is not focused")
	}
	app.Focus.Focus(first)
	if !app.Focus.Focused(first) || app.Focus.Focused(second) {
		t.Fatal("Focus did not move")
	}
	app.WindowMgr.Blur(t, first)
	app.WindowMgr.Focus(t, second)
	app.Focus.Blur()
	if app.Focus.Focused(first) || app.Focus.Focused(second) || len(app.Focus.Keys()) != 0 {
		t.Fatalf("after Blur: raised %v", app.Focus.Keys())
	}
	app.WindowMgr.Hide(t, second)
	app.WindowMgr.Show(t, second)
	app.WindowMgr.Move(t, second, appstorage.WindowBounds{X: 5, Y: 6, Width: 700, Height: 600})
	// The bounds are stored a moment after the move, and the window then comes back with them.
	testx.WaitUntil(t, 10*time.Second, func() (stored bool) {
		app.ReadDB(func(db *sql.DB) {
			var n int
			err := db.QueryRow("SELECT count(*) FROM windows WHERE key = ? AND bounds_json LIKE '%700%'", second).Scan(&n)
			stored = err == nil && n == 1
		})
		return stored
	})
	app.Restart()
	stored := slices.ContainsFunc(app.WindowMgr.Opened, func(r appstorage.WindowRecord) bool {
		return r.Key == second && r.Bounds != nil && r.Bounds.Width == 700
	})
	if !stored {
		t.Fatalf("moved bounds lost: %+v", app.WindowMgr.Opened)
	}
	app.Notifications.Cleared()

	release := app.HoldFlush()
	release()
	app.RequestQuit(t)
	app.WaitExit(t)
	if err := app.Call(context.Background(), "SettingsService.GetAll", nil, nil); !errors.Is(err, wireapp.ErrNoBackend) {
		t.Fatalf("call after quit: %v", err)
	}
}

func TestSnapshotAndKillDuring(t *testing.T) {
	app := wireapp.New(t)
	kept, err := createTask(app, "kept")
	if err != nil {
		t.Fatal(err)
	}
	snap := app.Snapshot()
	if !snap.Has("kira.db") {
		t.Fatal("snapshot without a database")
	}
	lost, err := createTask(app, "lost")
	if err != nil {
		t.Fatal(err)
	}
	app.CrashTo(snap)
	if ids := taskIDs(t, app); !slices.Contains(ids, kept) || slices.Contains(ids, lost) {
		t.Fatalf("after CrashTo: %v, want %s without %s", ids, kept, lost)
	}

	var made string
	err = app.KillDuring(t, func() (err error) {
		made, err = createTask(app, "during")
		return err
	})
	app.Revive()
	// Answered means kept; unanswered may be either way.
	if ids := taskIDs(t, app); err == nil && !slices.Contains(ids, made) {
		t.Fatalf("answered task %s is lost: %v", made, ids)
	}
	app.ReadDB(func(db *sql.DB) {
		var check string
		if err := db.QueryRow("PRAGMA integrity_check").Scan(&check); err != nil || check != "ok" {
			t.Fatalf("integrity_check: %q %v", check, err)
		}
	})
}
