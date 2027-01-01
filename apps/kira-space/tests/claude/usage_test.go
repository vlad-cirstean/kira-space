package claude

import (
	"encoding/json"
	"os"
	"path/filepath"
	"sort"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/agentcfg"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/agentusage"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// TestAgentUsageStatusLine checks the real TUI's statusline payload feeds the usage widget: the
// app's own status_line command copies the payload to a test-temp file, and when the payload has
// rate_limits the service shows the five-hour window.
func TestAgentUsageStatusLine(t *testing.T) {
	f := newAdeFixture(t, nil)
	capture := filepath.Join(t.TempDir(), "statusline.json")
	doc := map[string]any{"claude": map[string]any{"status_line": map[string]any{
		"command": "cat > " + capture + ".tmp && mv " + capture + ".tmp " + capture,
	}}}
	text, err := json.Marshal(doc) // JSON is YAML
	if err != nil {
		t.Fatal(err)
	}
	svc := f.W.AgentSettingsSvc
	cur, err := svc.Get()
	if err != nil {
		t.Fatal(err)
	}
	if v, err := svc.Save(agentcfg.SaveArgs{Text: string(text) + "\n", BaseHash: cur.Hash}); err != nil || v.Problem != nil {
		t.Fatalf("Save = %+v, %v", v, err)
	}
	task := f.createTask(t, "Real usage")
	launch, mark := f.openOrchestrator(t, task, "feat/usage")
	if err := f.W.AdeTask.Send(ctx, adewire.SendArgs{SessionID: launch.SessionID, Message: "Reply with the single word ready."}); err != nil {
		t.Fatalf("Send: %v", err)
	}
	f.waitTurns(t, mark, launch.TerminalID, 1)

	// The first render has no rate_limits; later ones carry them for a subscription login.
	var payload map[string]any
	for deadline := time.Now().Add(time.Minute); ; time.Sleep(time.Second) {
		raw, err := os.ReadFile(capture)
		var p map[string]any
		if err == nil && json.Unmarshal(raw, &p) == nil {
			payload = p
		}
		if _, ok := payload["rate_limits"]; ok || time.Now().After(deadline) {
			break
		}
	}
	if payload == nil {
		t.Fatal("the status_line command never ran")
	}
	keys := make([]string, 0, len(payload))
	for k := range payload {
		keys = append(keys, k)
	}
	sort.Strings(keys)
	t.Logf("statusline payload top-level keys: %v", keys)
	if _, ok := payload["rate_limits"]; !ok {
		t.Fatal("statusline payload lacks rate_limits: this test needs a claude login with subscription rate-limit windows")
	}
	testx.WaitUntil(t, 90*time.Second, func() bool {
		snap, err := f.W.AgentUsageSvc.Get()
		return err == nil && snap.State == agentusage.StateOK && snap.FiveHour != nil
	})
}
