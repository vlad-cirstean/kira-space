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

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/agentusage"
	"github.com/kirathecat/kira-studio/internal/flowtest"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// A runner-hosted agent outlives the desktop, and the desktop's listener gets a fresh socket and
// key each start. The status line still reports usage after the restart because the shim posts
// through the hook endpoint (the runner relay), not a desktop-only socket.
func TestUsageAfterRestart(t *testing.T) {
	flag := holdDir(t)
	t.Setenv("CLAUDE_CONFIG_DIR", "")
	app := wireapp.New(t, wireapp.WithRunner(), wireapp.WithTrackerGrace(time.Second))
	claude(app, map[string][]fakeagent.Action{"*": {{WaitFile: flag("agent")}, {Name: "done"}}})
	releaseHolds(t, flag, "agent")
	repo, _ := app.CloneWithMain(filepath.Join(app.Work, "api"))
	rec := app.ImportRepo(t, repo.Dir)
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
	report := func(payload string) {
		t.Helper()
		cmd := exec.Command("sh", "-c", doc.StatusLine.Command)
		cmd.Env = append(os.Environ(), "TMPDIR="+t.TempDir())
		for k, v := range env {
			cmd.Env = append(cmd.Env, k+"="+v)
		}
		cmd.Stdin = strings.NewReader(payload)
		if out, err := cmd.CombinedOutput(); err != nil {
			t.Fatalf("statusLine command: %v\n%s", err, out)
		}
	}
	report(payload)
	var snap agentusage.Snapshot
	testx.WaitUntil(t, waitFor, func() bool {
		var err error
		snap, err = app.W.AgentUsageSvc.Get()
		return err == nil && snap.State == agentusage.StateOK && snap.FiveHour != nil && snap.SevenDay != nil
	})
	if snap.FiveHour.UsedPercent != 23.5 || snap.SevenDay.UsedPercent != 41.2 {
		t.Fatalf("snapshot = %+v, want 23.5%% and 41.2%%", snap)
	}
	app.Contract(t, "agent-usage", "AgentUsageService.Get#session", snap, flowtest.Mask("resetsAt", "updatedAt"))

	// A replayed reading from an older window must not replace the newer one.
	report(fmt.Sprintf(`{"model":{"id":"x"},"rate_limits":{"five_hour":{"used_percentage":5,"resets_at":%d},"seven_day":{"used_percentage":5,"resets_at":%d}}}`, fiveReset-3600, sevenReset-3600))
	if got, err := app.W.AgentUsageSvc.Get(); err != nil || got.FiveHour.UsedPercent != 23.5 || got.SevenDay.UsedPercent != 41.2 {
		t.Fatalf("after stale replay snapshot = %+v (%v), want 23.5%% and 41.2%%", got, err)
	}

	// The command returns before the desktop reads it: each replay rides with a newer reading of
	// the other window, so the wait for that one shows the replay was read.
	reading := func(five float64, fiveAt int64, seven float64, sevenAt int64) agentusage.Snapshot {
		t.Helper()
		report(fmt.Sprintf(`{"model":{"id":"x"},"rate_limits":{"five_hour":{"used_percentage":%g,"resets_at":%d},"seven_day":{"used_percentage":%g,"resets_at":%d}}}`, five, fiveAt, seven, sevenAt))
		var got agentusage.Snapshot
		testx.WaitUntil(t, waitFor, func() bool {
			var err error
			got, err = app.W.AgentUsageSvc.Get()
			return err == nil && got.FiveHour != nil && got.SevenDay != nil &&
				(got.SevenDay.UsedPercent == seven || got.FiveHour.UsedPercent == five && fiveAt == fiveReset)
		})
		return got
	}
	if got := reading(5, fiveReset-3600, 42, sevenReset); got.FiveHour.UsedPercent != 23.5 {
		t.Fatalf("a replayed five-hour reading replaced the newer one: %+v", got.FiveHour)
	}
	if got := reading(24, fiveReset, 5, sevenReset-3600); got.SevenDay.UsedPercent != 42 {
		t.Fatalf("a replayed seven-day reading replaced the newer one: %+v", got.SevenDay)
	}

	if err := os.WriteFile(flag("agent"), nil, 0o644); err != nil {
		t.Fatal(err)
	}
	waitSession(t, app, launch.SessionID, "stopped")
}
