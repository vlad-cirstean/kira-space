package wireapp_test

import (
	"context"
	"database/sql"
	"encoding/base64"
	"io"
	"net"
	"net/http"
	"net/http/httptest"
	"net/url"
	"os"
	"os/exec"
	"path/filepath"
	"slices"
	"strconv"
	"strings"
	"sync/atomic"
	"testing"
	"time"

	"github.com/modelcontextprotocol/go-sdk/mcp"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/fakeaz"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp/testopts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/agentcfg"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/agentsvc"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/connections"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/docker"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/environments"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/filehandlers"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/localauth"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/oplog"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/scriptruns"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/scripts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/internal/releaseline"
	"github.com/kirathecat/kira-studio/internal/testx"
)

const (
	effectWait   = 20 * time.Second
	releaseAsset = "test.dmg"
)

var (
	ctx         = context.Background()
	effectStart = time.Date(2001, 2, 3, 4, 0, 0, 0, time.UTC)
)

func must[T any](t testing.TB) func(T, error) T {
	return func(v T, err error) T {
		t.Helper()
		if err != nil {
			t.Fatal(err)
		}
		return v
	}
}

func freePort(t *testing.T) int {
	t.Helper()
	l := must[net.Listener](t)(net.Listen("tcp", "127.0.0.1:0"))
	defer l.Close()
	return l.Addr().(*net.TCPAddr).Port
}

func TestEffectSecretsUnavailable(t *testing.T) {
	app := wireapp.New(t, wireapp.WithoutSecretStore())
	if s := must[scripts.Snapshot](t)(app.W.CustomScripts.List()); s.SecretStorage.Available {
		t.Fatal("secret storage is available")
	}
}

func TestEffectLoginEnvironment(t *testing.T) {
	dir := t.TempDir()
	marker := filepath.Join(dir, "probed")
	shell := filepath.Join(dir, "sh")
	if err := os.WriteFile(shell, []byte("#!/bin/sh\ntouch "+marker+"\nexec /bin/sh \"$@\"\n"), 0o755); err != nil {
		t.Fatal(err)
	}
	wireapp.New(t, wireapp.WithEnv("SHELL", shell), wireapp.WithLoginShell())
	testx.WaitUntil(t, effectWait, func() bool {
		_, err := os.Stat(marker)
		return err == nil
	})
}

func TestEffectPhonePageOnLoopback(t *testing.T) {
	app := wireapp.New(t)
	st := startPhoneServer(t, app)
	u := must[*url.URL](t)(url.Parse(st.AppURL))
	if !st.Running || u.Hostname() != "127.0.0.1" {
		t.Fatalf("phone server: %+v", st)
	}
	res, err := http.Get(st.AppURL)
	if err != nil {
		t.Fatal(err)
	}
	defer res.Body.Close()
	if body := must[[]byte](t)(io.ReadAll(res.Body)); res.StatusCode != http.StatusOK || len(body) == 0 {
		t.Fatalf("page: %d %q", res.StatusCode, body)
	}
}

func TestEffectClocks(t *testing.T) {
	start := effectStart
	app := wireapp.New(t, wireapp.WithClock(start), wireapp.WithTaskClock(start), wireapp.WithMobileClock(start))
	// A recurring script gives the scheduler something to sleep for.
	must[scripts.CustomScript](t)(app.W.CustomScripts.Create(bridge.CustomScriptsCreateArgs{Fields: scripts.CustomScriptFields{
		Name: "tick", Kind: scripts.KindScript, Command: "true", Color: "blue",
		Schedule: &scripts.Schedule{Cron: "0 9 * * *", Timezone: "UTC", Enabled: true},
	}}))
	clock := app.Clock(testseam.ClockScheduler)
	if !clock.BlockUntil(1, effectWait) {
		t.Fatal("nothing sleeps on the scheduler clock")
	}
	clock.Advance(time.Second)
	at := func() time.Time {
		return time.UnixMilli(must[adewire.Task](t)(app.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{Title: "t"})).CreatedAt).UTC()
	}
	if got := at(); !got.Equal(start) {
		t.Fatalf("task clock: %s", got)
	}
	app.Clock(testseam.ClockTasks).Advance(time.Hour)
	if got := at(); !got.Equal(start.Add(time.Hour)) {
		t.Fatalf("task clock after Advance: %s", got)
	}
	app.Clock(testseam.ClockPhone).Advance(time.Hour)
	// A pairing request expires a few minutes after the phone server's clock.
	expires := time.UnixMilli(parkPairing(t, app).ExpiresAtMs).UTC()
	if after := start.Add(time.Hour); expires.Before(after) || expires.After(after.Add(time.Hour)) {
		t.Fatalf("phone clock after Advance: pairing expires %s", expires)
	}
}

// parkPairing asks the phone server to pair and returns the prompt it raises.
func parkPairing(t *testing.T, app *wireapp.App) bridge.MobilePairingRequest {
	t.Helper()
	base := strings.TrimSuffix(startPhoneServer(t, app).AppURL, "/")
	req, err := http.NewRequestWithContext(t.Context(), http.MethodPost, base+"/api/pair",
		strings.NewReader(`{"label":"phone","code":"4821"}`))
	if err != nil {
		t.Fatal(err)
	}
	req.Header.Set("Origin", base)
	req.Header.Set("Content-Type", "application/json")
	go func() {
		// Parked until the desktop answers; the end of the test cancels it.
		if res, err := http.DefaultClient.Do(req); err == nil {
			_ = res.Body.Close()
		}
	}()
	var pending *bridge.MobilePairingRequest
	testx.WaitUntil(t, effectWait, func() bool {
		pending = app.W.Mobile.PendingPairing().Pending
		return pending != nil
	})
	return *pending
}

func startPhoneServer(t *testing.T, app *wireapp.App) bridge.MobileStatus {
	t.Helper()
	must[bridge.MobileStatus](t)(app.W.Mobile.TrustCurrentNetwork())
	must[bridge.MobileStatus](t)(app.W.Mobile.SetPort(bridge.MobileSetPortArgs{Port: freePort(t)}))
	return must[bridge.MobileStatus](t)(app.W.Mobile.SetEnabled(bridge.MobileSetEnabledArgs{Enabled: true}))
}

func TestEffectSmartTimeout(t *testing.T) {
	app := wireapp.New(t, wireapp.WithSmartTimeout(2*time.Second))
	app.Scenario(sleeper())
	rec := must[scripts.CustomScript](t)(app.W.CustomScripts.Create(bridge.CustomScriptsCreateArgs{
		Fields: scripts.CustomScriptFields{Name: "ask", Kind: scripts.KindSmart, Command: "go", Color: "blue"},
	}))
	runSmartToTimeout(t, app, rec.ID)
}

func TestEffectDbMcp(t *testing.T) {
	port := freePort(t)
	app := wireapp.New(t, wireapp.WithDbMcpLimits("rows"), wireapp.WithApprovalTimeout(2*time.Second),
		wireapp.WithApprovalHeldCaps(1<<20, 1<<21), wireapp.WithWindowFocus(),
		wireapp.WithOptions(func(d *testopts.Document) { d.DbMcp.Port = port }))
	conn := sqliteConn(t, app)
	grant := must[testseam.Grant](t)(app.Test.DbMcpGrant(ctx, testseam.DbMcpGrantArgs{SessionID: "s"}))
	if st := app.W.DbMcp.Status(); !strings.Contains(st.Command, ":"+strconv.Itoa(port)+"/") {
		t.Fatalf("server not on port %d: %+v", port, st)
	}
	tools := app.DbTools(grant)
	if out := query(t, tools, conn, "select body from notes /* big */", "read"); !strings.Contains(out, "5000") {
		t.Fatalf("extra limit: %s", out)
	}
	app.Focus.Blur()
	if out := query(t, tools, conn, "insert into notes (body) values ('x')", "write"); strings.Contains(out, "affected") {
		t.Fatalf("an unanswered write ran: %s", out)
	}
	if len(app.Focus.Keys()) == 0 {
		t.Fatal("the approval raised no window")
	}
	if res := app.W.DbMcp.InstallAgent(ctx); res.Outcome != "installed" || len(app.McpInstaller.InstallCalls()) == 0 {
		t.Fatalf("InstallAgent: %+v", res)
	}
}

func query(t *testing.T, tools *mcp.ClientSession, connID, text, mode string) string {
	t.Helper()
	res := must[*mcp.CallToolResult](t)(tools.CallTool(ctx, &mcp.CallToolParams{
		Name:      "run_query",
		Arguments: map[string]any{"connectionId": connID, "sql": text, "path": "", "mode": mode},
	}))
	var b strings.Builder
	for _, c := range res.Content {
		if tc, ok := c.(*mcp.TextContent); ok {
			b.WriteString(tc.Text)
		}
	}
	return b.String()
}

// sqliteConn saves a connection the database MCP server exposes, and turns the server on.
func sqliteConn(t *testing.T, app *wireapp.App) string {
	t.Helper()
	path := filepath.Join(app.Work, "mcp.db")
	db := must[*sql.DB](t)(sql.Open("sqlite", path))
	defer db.Close()
	if _, err := db.Exec("create table notes (id integer primary key, body text)"); err != nil {
		t.Fatal(err)
	}
	conn := must[model.ConnectionSummary](t)(app.W.Connections.Create(connections.Input{ConnectionFields: model.ConnectionFields{
		Name: "notes", Kind: "sqlite", Color: "teal", Mode: "fields", Database: &path, Options: map[string]any{},
		McpEnabled: true, McpReadMode: "allow", McpWriteMode: "prompt", McpDdlMode: "deny",
	}}))
	must[bridge.DbMcpStatus](t)(app.W.DbMcp.SetEnabled(bridge.DbMcpSetEnabledArgs{Enabled: true}))
	return conn.ID
}

func TestEffectStartOperation(t *testing.T) {
	app := wireapp.New(t)
	op := must[testseam.StartOperationResult](t)(app.Test.StartOperation(ctx, testseam.StartOperationArgs{
		TaskID: "task", Category: oplog.CategoryGit, Kind: "fetch", Subject: "origin",
		Trigger: oplog.TriggerMCP, Module: oplog.ModuleADE,
	}))
	row := func() oplog.Record {
		for _, r := range must[[]oplog.Record](t)(app.W.Ops.Recent(bridge.OpsRecentArgs{Limit: 50})) {
			if r.ID == op.OpID {
				return r
			}
		}
		return oplog.Record{}
	}
	got := row()
	if got.Status != oplog.StatusRunning || !got.Cancellable || got.TaskID != "task" || got.Category != oplog.CategoryGit ||
		got.Kind != "fetch" || got.Subject != "origin" || got.Trigger != oplog.TriggerMCP || got.Module != oplog.ModuleADE {
		t.Fatalf("op row = %+v", got)
	}
	if err := app.W.Ops.Cancel(bridge.OpsCancelArgs{OpID: op.OpID}); err != nil {
		t.Fatal(err)
	}
	testx.WaitUntil(t, effectWait, func() bool { return row().Status == oplog.StatusCancelled })
}

func TestEffectExecuteWithoutOpID(t *testing.T) {
	app := wireapp.New(t)
	conn := sqliteConn(t, app)
	must[model.ConnectionState](t)(app.W.Connections.Connect(bridge.ConnectionsIDArgs{ID: conn}))
	args := testseam.ExecuteWithoutOpIDArgs{ConnectionID: conn, Statements: []string{"select 1"}}
	if err := app.Test.ExecuteWithoutOpID(ctx, args); err != nil {
		t.Fatal(err)
	}
	testx.WaitUntil(t, effectWait, func() bool {
		rows := must[[]oplog.Record](t)(app.W.Ops.Recent(bridge.OpsRecentArgs{Limit: 50}))
		return slices.ContainsFunc(rows, func(r oplog.Record) bool { return r.Kind == "execute" && ids.IsUUID(r.ID) })
	})
}

func TestEffectSandboxPolicy(t *testing.T) {
	app := wireapp.New(t, wireapp.WithSandbox(testopts.Sandbox{Mode: testopts.SandboxFake, Enforced: true}))
	if _, err := app.Test.Sandbox(ctx); err != nil {
		t.Fatal(err)
	}
	system := wireapp.New(t, wireapp.WithSandbox(testopts.Sandbox{Mode: testopts.SandboxSystem}))
	if _, err := system.Test.Sandbox(ctx); err == nil {
		t.Fatal("the system sandbox answers as the fake")
	}
}

func TestEffectGhAbsent(t *testing.T) {
	app := wireapp.New(t, wireapp.WithoutGh())
	tools := must[bridge.ToolsResult](t)(app.W.GitHost.Tools(ctx, bridge.ToolsArgs{Refresh: true}))
	for _, tool := range tools.Tools {
		if tool.Provider == "github" && tool.Status.Kind != "notFound" {
			t.Fatalf("gh: %+v", tool.Status)
		}
	}
}

func TestEffectAz(t *testing.T) {
	az := fakeaz.New()
	app := wireapp.New(t, wireapp.WithAzure(az))
	tools := func() {
		must[bridge.ToolsResult](t)(app.W.GitHost.Tools(ctx, bridge.ToolsArgs{}))
	}
	tools()
	first := len(az.Calls())
	tools()
	if len(az.Calls()) != first {
		t.Fatal("az was asked again within its cache time")
	}
	before := len(az.Calls())
	if before == 0 {
		t.Fatal("az was not asked")
	}
	app.Clock(testseam.ClockAz).Advance(time.Hour)
	tools()
	if len(az.Calls()) == before {
		t.Fatal("az was not asked again")
	}
}

func TestEffectUpdateOffer(t *testing.T) {
	srv := releaseServer(t)
	app := wireapp.New(t, wireapp.WithOptions(func(d *testopts.Document) {
		d.Update = testopts.Update{Running: "0.0.1", Server: srv, Asset: releaseAsset}
	}))
	st := must[bridge.UpdateStatus](t)(app.W.Update.Check(ctx))
	if st.CurrentVersion != "0.0.1" || !st.UpdateAvailable {
		t.Fatalf("status: %+v", st)
	}
}

func TestEffectUpdateChecker(t *testing.T) {
	var asked atomic.Int32
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		asked.Add(1)
		http.NotFound(w, r)
	}))
	t.Cleanup(srv.Close)
	app := wireapp.New(t, wireapp.WithUpdateChecker("0.0.1", srv.URL))
	// The stand-in serves no index, so the check may report its failure.
	st, _ := app.W.Update.Check(ctx)
	if asked.Load() == 0 {
		t.Fatalf("the release server was not asked: %+v", st)
	}
}

func TestEffectFakeDocker(t *testing.T) {
	app := wireapp.New(t, wireapp.WithFakeDocker())
	app.Scenario(fakeagent.Scenario{Docker: []fakeagent.KubectlRule{
		{Match: "--version", Stdout: "Docker version 27.1.1, build abc123\n"},
	}})
	res := must[bridge.ExecToolsResult](t)(app.W.DbMcp.ExecTools(ctx, bridge.ExecToolsArgs{}))
	i := slices.IndexFunc(res.Tools, func(e bridge.ExecTool) bool { return e.Binary == "docker" })
	if i < 0 || res.Tools[i].Status.Version != "27.1.1" {
		t.Fatalf("docker: %+v", res.Tools)
	}
}

func TestEffectOpenCode(t *testing.T) {
	app := wireapp.New(t, wireapp.WithOpenCode())
	list := must[[]agentsvc.Entry](t)(app.W.AgentSvc.List())
	if !slices.ContainsFunc(list, func(e agentsvc.Entry) bool { return e.ID == "opencode" && e.Available }) {
		t.Fatalf("providers: %+v", list)
	}
}

func TestEffectGitGate(t *testing.T) {
	gate := t.TempDir()
	// The gate stays open while this file is there.
	if err := os.WriteFile(filepath.Join(gate, "release"), nil, 0o644); err != nil {
		t.Fatal(err)
	}
	app := wireapp.New(t, wireapp.WithGitGate(gate))
	startTask(t, app)
	log, err := os.ReadFile(filepath.Join(gate, "log"))
	if err != nil || !strings.Contains(string(log), "start proj add") {
		t.Fatalf("gate log: %q %v", log, err)
	}
}

func TestEffectBootProbe(t *testing.T) {
	boots := &wireapp.BootGen{}
	boots.Bump()
	app := wireapp.New(t, wireapp.WithDockerOptions(testopts.Docker{}, boots))
	must[docker.RestoreState](t)(app.W.Docker.RestoreState())
	// The backend probes a boot only on an engine that answers.
	if exec.Command("docker", "info").Run() != nil {
		return
	}
	testx.WaitUntil(t, effectWait, func() bool { return wireapp.Covered(testseam.DockerBootProbe) })
}

func TestEffectWayland(t *testing.T) {
	app := wireapp.New(t, wireapp.WithWayland())
	if st, err := app.W.Capture.Status(ctx); err != nil || st.State != "requested" {
		t.Fatalf("hotkey: %+v %v", st, err)
	}
}

func TestEffectHostSeams(t *testing.T) {
	files := wireapp.NewFakeHandlers()
	app := wireapp.New(t, wireapp.WithFileHandlers(files))

	app.OSAuth.Script(true, localauth.Cancelled)
	res := must[bridge.ApiUnlockResult](t)(app.W.VariablesEdit.Unlock(bridge.ApiUnlockArgs{
		Edits: []environments.VariableEdit{{Scope: "environment", OwnerID: "x", Op: environments.OpUnlock, Name: "n"}},
	}))
	if res.Outcome != "cancelled" || len(app.OSAuth.Prompts) != 1 {
		t.Fatalf("unlock: %+v, prompts %v", res, app.OSAuth.Prompts)
	}

	app.W.KeepAwake.SetManual(bridge.KeepAwakeSetManualArgs{Enabled: true})
	testx.WaitUntil(t, effectWait, app.KeepAwake.Held)
	app.W.KeepAwake.SetManual(bridge.KeepAwakeSetManualArgs{Enabled: false})
	testx.WaitUntil(t, effectWait, func() bool { return !app.KeepAwake.Held() })

	app.ImageClipboard.SetMulti(true)
	if got := must[bridge.ProofShotClipboard](t)(app.W.Proof.ShotClipboard()); !got.MultiImage {
		t.Fatal("no multi-image clipboard")
	}
	clip := must[bridge.ProofShotClipResult](t)(app.W.Proof.OpenShotClip())
	png := base64.StdEncoding.EncodeToString([]byte("\x89PNG\r\n\x1a\nx"))
	if err := app.W.Proof.AddShotClip(bridge.ProofAddShotClipArgs{ClipID: clip.ID, Filename: "a.png", PngBase64: png}); err != nil {
		t.Fatal(err)
	}
	must[bridge.ProofCommitShotClipResult](t)(app.W.Proof.CommitShotClip(bridge.ProofShotClipArgs{ClipID: clip.ID}))

	must[filehandlers.StatusResult](t)(app.W.FileHandlersSvc.Status())
	must[filehandlers.SetResult](t)(app.W.FileHandlersSvc.Set(filehandlers.SetArgs{Exts: []string{"json"}, On: true}))
	must[filehandlers.SetResult](t)(app.W.FileHandlersSvc.Set(filehandlers.SetArgs{Exts: []string{"json"}, On: false}))

	editorOpens(t, app)
}

// editorOpens opens a task branch's worktree in the code editor.
func editorOpens(t *testing.T, app *wireapp.App) {
	t.Helper()
	repo := app.NewRepo("edit")
	repo.Commit("init", map[string]string{"a.txt": "a\n"})
	repo.Git("worktree", "add", "-b", "feat/a", filepath.Join(app.Work, "edit-wt"))
	rec := must[model.CodeRepo](t)(app.W.CodeWorkspace.ImportRepo(ctx, bridge.CodeWorkspaceImportArgs{Path: repo.Dir}))
	task := must[adewire.Task](t)(app.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{Title: "Edit", CodeRepoIDs: []string{rec.ID}}))
	must[adewire.AddExistingBranchResult](t)(app.W.AdeTask.AddExistingBranch(ctx, adewire.AddExistingBranchArgs{
		TaskID: task.ID, CodeRepoID: rec.ID, Name: "feat/a",
	}))
	board := must[adewire.Board](t)(app.W.AdeTask.Board(ctx))
	i := slices.IndexFunc(board.Branches, func(b adewire.Branch) bool { return b.TaskID == task.ID && b.Worktree != "" })
	if i < 0 {
		t.Fatalf("no worktree branch on the board: %+v", board.Branches)
	}
	if err := app.W.AdeTask.TaskFileOpenInEditor(ctx, bridge.AdeTaskFileArgs{BranchID: board.Branches[i].ID}); err != nil {
		t.Fatal(err)
	}
	if len(app.Editor.Opened()) != 1 {
		t.Fatalf("editor: %v", app.Editor.Opened())
	}
}

func sleeper() fakeagent.Scenario {
	return fakeagent.Scenario{Claude: map[string][]fakeagent.Action{"*": {{Name: "sleep"}}}}
}

func runSmartToTimeout(t *testing.T, app *wireapp.App, scriptID string) {
	t.Helper()
	args := scriptruns.RunArgs{ScriptID: scriptID}
	pv := must[scriptruns.Preview](t)(app.W.ScriptRuns.Preview(args))
	started := must[scriptruns.Started](t)(app.W.ScriptRuns.Start(scriptruns.StartArgs{RunArgs: args, Hash: pv.Hash}))
	var run scriptruns.Run
	testx.WaitUntil(t, effectWait, func() bool {
		run = must[scriptruns.Run](t)(app.W.ScriptRuns.Get(scriptruns.IDArgs{ID: started.RunID}))
		return run.State == "failed"
	})
	if run.Outcome == nil || run.Outcome.Source != "timeout" {
		t.Fatalf("outcome: %+v", run.Outcome)
	}
}

// releaseServer serves a release index with one newer release.
func releaseServer(t *testing.T) string {
	t.Helper()
	index, err := releaseline.FormatIndex([]releaseline.Release{{Tag: "v0.0.2", Assets: []releaseline.Asset{{
		ID: 1, Name: releaseAsset, State: "uploaded", Size: 10, Digest: "sha256:" + strings.Repeat("0", 64),
	}}}}, releaseAsset, "")
	if err != nil {
		t.Fatal(err)
	}
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, _ *http.Request) { _, _ = io.WriteString(w, index) }))
	t.Cleanup(srv.Close)
	return srv.URL
}

// Two identical events inside the cooldown notify once; a tiny cooldown lets both through.
func TestEffectNotifyCooldown(t *testing.T) {
	for _, tc := range []struct {
		name string
		opts []wireapp.Opt
		want int
	}{
		{"default", nil, 1},
		{"tiny", []wireapp.Opt{wireapp.WithNotifyCooldown(time.Nanosecond)}, 2},
	} {
		t.Run(tc.name, func(t *testing.T) {
			app := wireapp.New(t, tc.opts...)
			needsInput(t, app)
			needsInput(t, app)
			testx.WaitUntil(t, effectWait, func() bool { return len(app.Notifications.Shown()) >= tc.want })
			if got := app.Notifications.Shown(); len(got) != tc.want {
				t.Fatalf("notifications = %+v, want %d", got, tc.want)
			}
		})
	}
}

// needsInput pipes a permission prompt through the real hook shim, as a running claude does.
func needsInput(t *testing.T, app *wireapp.App) {
	t.Helper()
	hooks := must[testseam.AgentHooksResult](t)(app.Test.AgentHooks(ctx, testseam.AgentHooksArgs{
		Provider: "claude", TerminalID: "tab-1", Command: "claude",
	}))
	cmd := exec.Command(filepath.Join(filepath.Dir(hooks.SettingsPath), "hook"))
	cmd.Env = append(os.Environ(), hooks.Env...)
	cmd.Stdin = strings.NewReader(`{"hook_event_name":"Notification","session_id":"s","notification_type":"permission_prompt","message":"allow?"}`)
	if out, err := cmd.CombinedOutput(); err != nil {
		t.Fatalf("hook shim: %v\n%s", err, out)
	}
	if err := app.Test.FlushAgentHooks(ctx); err != nil {
		t.Fatal(err)
	}
}

// A zero-length TTL lists the agent's MCP servers on every call.
func TestEffectMCPListTTL(t *testing.T) {
	for _, tc := range []struct {
		name string
		opts []wireapp.Opt
		want int
	}{
		{"default", nil, 1},
		{"tiny", []wireapp.Opt{wireapp.WithMCPListTTL(time.Nanosecond)}, 2},
	} {
		t.Run(tc.name, func(t *testing.T) {
			app := wireapp.New(t, tc.opts...)
			app.SetHermetic(t, false)
			for range 2 {
				must[agentcfg.ServerList](t)(app.W.ScriptRuns.McpServers())
			}
			runs, err := filepath.Glob(filepath.Join(app.FakeDir, "mcp-list-*.args"))
			if err != nil || len(runs) != tc.want {
				t.Fatalf("mcp list ran %d times (%v), want %d", len(runs), err, tc.want)
			}
		})
	}
}

// Without the CLI on PATH, claude is unavailable unless a system path names it.
func TestEffectClaudeSystemPaths(t *testing.T) {
	system := filepath.Join(t.TempDir(), "claude")
	if err := os.WriteFile(system, []byte("#!/bin/sh\necho 2.0.0\n"), 0o755); err != nil {
		t.Fatal(err)
	}
	for _, tc := range []struct {
		name string
		opts []wireapp.Opt
		want bool
	}{
		{"cleared", nil, false},
		{"set", []wireapp.Opt{wireapp.WithClaudeSystemPaths(system)}, true},
	} {
		t.Run(tc.name, func(t *testing.T) {
			app := wireapp.New(t, tc.opts...)
			if err := os.Remove(filepath.Join(app.BinDir, "claude")); err != nil {
				t.Fatal(err)
			}
			// A login shell that adds nothing, so no system install is found on PATH.
			stub := filepath.Join(app.BinDir, "stub-shell")
			if err := os.WriteFile(stub, []byte("#!/bin/sh\nexit 1\n"), 0o755); err != nil {
				t.Fatal(err)
			}
			app.Setenv("SHELL", stub)
			app.Setenv("PATH", app.BinDir)
			app.Restart()
			list := must[[]agentsvc.Entry](t)(app.W.AgentSvc.List())
			i := slices.IndexFunc(list, func(e agentsvc.Entry) bool { return e.ID == "claude" })
			if i < 0 || list[i].Available != tc.want {
				t.Fatalf("providers = %+v, want claude available = %v", list, tc.want)
			}
		})
	}
}
