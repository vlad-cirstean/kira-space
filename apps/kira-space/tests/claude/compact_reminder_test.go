package claude

import (
	"crypto/rand"
	"encoding/hex"
	"fmt"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/harness/claude/hooks"
)

// listener starts Kira's own hook listener with answer wired and returns the settings path and env
// a claude launch needs to report into it.
func listener(t *testing.T, answer func(harness.AgentEvent) string) (settings string, env []string) {
	t.Helper()
	srv, err := hooks.New(harness.HookOptions{OnEvent: func(harness.AgentEvent) {}, Answer: answer})
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = srv.Close() })
	return srv.SettingsPath(), srv.Env("t1")
}

func randMarker(t *testing.T, prefix string) string {
	t.Helper()
	b := make([]byte, 6)
	if _, err := rand.Read(b); err != nil {
		t.Fatal(err)
	}
	return prefix + hex.EncodeToString(b)
}

// TestCompactReminder checks the real claude takes the text Kira's hook listener answers a
// compacted SessionStart with into its context.
func TestCompactReminder(t *testing.T) {
	app := newRealApp(t)
	t.Setenv("ANTHROPIC_MODEL", "sonnet")
	marker := randMarker(t, "reminder-")
	settings, env := listener(t, func(ev harness.AgentEvent) string {
		if ev.Event == harness.EventSessionStart && ev.Source == "compact" {
			return "Kira reminder: the compaction code word is " + marker + ". Quote it when asked."
		}
		return ""
	})
	dir := t.TempDir()
	app.seedClaudeJSON(t, dir)
	id := make([]byte, 16)
	if _, err := rand.Read(id); err != nil {
		t.Fatal(err)
	}
	id[6], id[8] = id[6]&0x0f|0x40, id[8]&0x3f|0x80
	session := fmt.Sprintf("%x-%x-%x-%x-%x", id[:4], id[4:6], id[6:8], id[8:10], id[10:])
	flags := []string{"--model", "sonnet", "--settings", settings, "--tools", ""}

	app.claudeP(t, dir, env, "Remember the word pineapple. Reply: ok.", append([]string{"--session-id", session}, flags...)...)
	app.claudeP(t, dir, env, "/compact", append([]string{"--resume", session}, flags...)...)
	out, _ := app.claudeP(t, dir, env, "What is the compaction code word from the Kira reminder? Reply with the word only.", append([]string{"--resume", session}, flags...)...)
	if reply := resultMsg(t, parseStream(out)).Result; !strings.Contains(reply, marker) {
		t.Fatalf("reply = %q, want the marker %s", reply, marker)
	}
}

// TestStopGate checks the real claude goes on after a Stop the listener answers with text, once,
// and stops when the next Stop is answered with nothing.
func TestStopGate(t *testing.T) {
	app := newRealApp(t)
	t.Setenv("ANTHROPIC_MODEL", "sonnet")
	marker := randMarker(t, "gate-")
	var stops int
	settings, env := listener(t, func(ev harness.AgentEvent) string {
		if ev.Event != harness.EventTurnEnd {
			return ""
		}
		stops++
		if stops == 1 {
			return "Kira gate: before you stop, reply with the word " + marker + " and nothing else."
		}
		return ""
	})
	dir := t.TempDir()
	app.seedClaudeJSON(t, dir)
	out, _ := app.claudeP(t, dir, env, "Reply: ok.", "--model", "sonnet", "--settings", settings, "--tools", "")
	if reply := resultMsg(t, parseStream(out)).Result; !strings.Contains(reply, marker) {
		t.Fatalf("reply = %q, want the marker %s after the gate", reply, marker)
	}
	if stops != 2 {
		t.Fatalf("answered %d stops, want 2: the blocked one and the one that passed", stops)
	}
}
