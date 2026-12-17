package adeflow_test

import (
	"database/sql"
	"encoding/json"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/agentusage"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/shell"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// A runner-hosted agent outlives the desktop, and the desktop's listener gets a fresh socket and
// key each start. The status line still reports usage after the restart because the shim posts
// through the hook endpoint (the runner relay), not a desktop-only socket.
func TestUsageAfterRestart(t *testing.T) {
	flag := holdDir(t)
	t.Setenv("CLAUDE_CONFIG_DIR", "")
	app := flowharness.New(t, flowharness.WithRunner(), flowharness.WithTrackerGrace(time.Second))
	claude(app, map[string][]fakeagent.Action{"*": {{WaitFile: flag("agent")}, {Name: "done"}}})
	releaseHolds(t, flag, "agent")
	repo, _ := cloneWithMain(app, filepath.Join(app.Work, "api"))
	rec := importRepo(t, app, repo.Dir)
	app.WindowMgr.OpenWindow(shell.WindowRecord{Key: sessionWindow})
	task := createTask(t, app, "Fix login", rec.ID)
	br, err := app.W.AdeTask.SetTaskBranch(ctx, adewire.SetTaskBranchArgs{BranchID: branchOf(t, board(t, app), task.ID, rec.ID).ID, Name: "feat/api-usage"})
	if err != nil {
		t.Fatal(err)
	}
	launch, err := app.W.AdeTask.StartAdHoc(ctx, adewire.StartAdHocArgs{BranchID: br.ID})
	if err != nil {
		t.Fatal(err)
	}
	openLaunch(t, app, launch)
	waitSession(t, app, launch.SessionID, "running")

	var env map[string]string
	testx.WaitUntil(t, waitFor, func() bool {
		raw, _ := os.ReadFile(filepath.Join(app.FakeDir, "api-1.env"))
		env = envOf(t, string(raw))
		return env["KIRA_AGENT_HOOK_SOCKET"] != ""
	})
	env["KIRA_TERMINAL_ID"] = launch.TerminalID
	var raw []byte
	testx.WaitUntil(t, waitFor, func() bool {
		var err error
		raw, err = os.ReadFile(filepath.Join(app.FakeDir, "api-1.settings"))
		return err == nil
	})
	var doc struct {
		StatusLine struct {
			Command string `json:"command"`
		} `json:"statusLine"`
	}
	if err := json.Unmarshal(raw, &doc); err != nil || doc.StatusLine.Command == "" {
		t.Fatalf("agent settings %q: want a statusLine command (%v)", raw, err)
	}

	app.RestartAfter(func(*sql.DB) {})

	fiveReset, sevenReset := time.Now().Add(2*time.Hour).Unix(), time.Now().Add(72*time.Hour).Unix()
	payload := fmt.Sprintf(`{"model":{"id":"x"},"rate_limits":{"five_hour":{"used_percentage":23.5,"resets_at":%d},"seven_day":{"used_percentage":41.2,"resets_at":%d}}}`, fiveReset, sevenReset)
	cmd := exec.Command("sh", "-c", doc.StatusLine.Command)
	cmd.Env = append(os.Environ(), "TMPDIR="+t.TempDir())
	for k, v := range env {
		cmd.Env = append(cmd.Env, k+"="+v)
	}
	cmd.Stdin = strings.NewReader(payload)
	if out, err := cmd.CombinedOutput(); err != nil {
		t.Fatalf("statusLine command: %v\n%s", err, out)
	}
	var snap agentusage.Snapshot
	testx.WaitUntil(t, waitFor, func() bool {
		var err error
		snap, err = app.W.AgentUsageSvc.Get()
		return err == nil && snap.State == agentusage.StateOK && snap.FiveHour != nil && snap.SevenDay != nil
	})
	if snap.FiveHour.UsedPercent != 23.5 || snap.SevenDay.UsedPercent != 41.2 {
		t.Fatalf("snapshot = %+v, want 23.5%% and 41.2%%", snap)
	}
	app.Contract(t, "agent-usage", "AgentUsageService.Get#session", snap, flowharness.Mask("resetsAt", "updatedAt"))

	// A replayed reading from an older window must not replace the newer one.
	app.W.AgentUsage.Ingest(agentusage.FromSession(5, fiveReset-3600), agentusage.FromSession(5, sevenReset-3600))
	if got, err := app.W.AgentUsageSvc.Get(); err != nil || got.FiveHour.UsedPercent != 23.5 || got.SevenDay.UsedPercent != 41.2 {
		t.Fatalf("after stale replay snapshot = %+v (%v), want 23.5%% and 41.2%%", got, err)
	}

	if err := os.WriteFile(flag("agent"), nil, 0o644); err != nil {
		t.Fatal(err)
	}
	waitSession(t, app, launch.SessionID, "stopped")
}
