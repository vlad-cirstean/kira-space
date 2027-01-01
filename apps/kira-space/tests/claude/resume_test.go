package claude

import (
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/scriptruns"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/scripts"
	"github.com/kirathecat/kira-studio/internal/testx"
)

func holdScript(t *testing.T, flag string) string {
	t.Helper()
	path := filepath.Join(t.TempDir(), "hold.sh")
	body := "#!/bin/sh\nwhile [ ! -e " + flag + " ]; do sleep 1; done\necho released\n"
	if err := os.WriteFile(path, []byte(body), 0o755); err != nil {
		t.Fatal(err)
	}
	return path
}

func TestSmartScriptResume(t *testing.T) {
	app := newRealApp(t)
	flag := filepath.Join(t.TempDir(), "flag")
	script := holdScript(t, flag)
	rec, err := app.W.CustomScripts.Create(bridge.CustomScriptsCreateArgs{Fields: scripts.CustomScriptFields{
		Name: "real", Kind: scripts.KindSmart, Color: "blue",
		Command: "Run exactly one Bash command: sh " + script + " . It is safe to run again: if an earlier call was cut off, run it again and inspect nothing first. Wait for it to finish, then reply with the word ok.",
		Smart:   &scripts.Smart{Model: claudeModel, MaxBudgetUSD: 0.2, Timeout: "5m", Tools: []string{"Bash"}, BashPatterns: []string{"sh:*"}},
	}})
	if err != nil {
		t.Fatalf("Create: %v", err)
	}
	args := scriptruns.RunArgs{ScriptID: rec.ID}
	pv, err := app.W.ScriptRuns.Preview(args)
	if err != nil {
		t.Fatalf("Preview: %v", err)
	}
	started, err := app.W.ScriptRuns.Start(scriptruns.StartArgs{RunArgs: args, Hash: pv.Hash})
	if err != nil {
		t.Fatalf("Start: %v", err)
	}
	testx.WaitUntil(t, testTimeout, func() bool {
		page, err := app.W.ScriptRuns.ReadLog(scriptruns.ReadLogArgs{ID: started.RunID})
		if err != nil {
			return false
		}
		for _, c := range page.Chunks {
			if strings.Contains(c.Text, "Bash") {
				return true
			}
		}
		return false
	})

	app.Restart()
	var stuck scriptruns.Run
	testx.WaitUntil(t, testTimeout, func() bool {
		stuck, _ = app.W.ScriptRuns.Get(scriptruns.IDArgs{ID: started.RunID})
		return stuck.Resumable
	})
	resumedStart, err := app.W.ScriptRuns.Resume(scriptruns.IDArgs{ID: started.RunID})
	if err != nil {
		t.Fatalf("Resume: %v", err)
	}
	if err := os.WriteFile(flag, nil, 0o644); err != nil {
		t.Fatal(err)
	}
	var resumed scriptruns.Run
	testx.WaitUntil(t, testTimeout, func() bool {
		resumed, _ = app.W.ScriptRuns.Get(scriptruns.IDArgs{ID: resumedStart.RunID})
		return resumed.State != "running"
	})
	o := resumed.Outcome
	if resumed.State != "done" || o == nil || !o.Reported || resumed.ResumedFrom != started.RunID || resumed.SessionID != stuck.SessionID {
		t.Fatalf("resumed run = %+v (outcome %+v), want done from %s on session %s", resumed, o, started.RunID, stuck.SessionID)
	}
	app.requireCostUnder(t)
}
