package claude

import (
	"crypto/rand"
	"encoding/hex"
	"fmt"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/harness/claude"
)

// TestCompactReminder checks the real claude re-injects the reminder Kira's settings carry after a
// compaction: the SessionStart hook with matcher compact is the only carrier.
func TestCompactReminder(t *testing.T) {
	app := newRealApp(t)
	b := make([]byte, 6)
	if _, err := rand.Read(b); err != nil {
		t.Fatal(err)
	}
	marker := "reminder-" + hex.EncodeToString(b)
	cfg, err := claude.New().RenderSettings(harness.AgentSettings{
		Reminder: "Kira reminder: the compaction code word is " + marker + ". Quote it when asked.",
	}, harness.LaunchHeadless)
	if err != nil || len(cfg.Files) != 1 || cfg.Files[0].Role != "settings" {
		t.Fatalf("RenderSettings = %+v, %v, want one settings file", cfg, err)
	}
	dir := t.TempDir()
	settings := filepath.Join(dir, "settings.json")
	writeFile(t, settings, string(cfg.Files[0].Data))
	app.seedClaudeJSON(t, dir)
	id := make([]byte, 16)
	if _, err := rand.Read(id); err != nil {
		t.Fatal(err)
	}
	id[6], id[8] = id[6]&0x0f|0x40, id[8]&0x3f|0x80
	session := fmt.Sprintf("%x-%x-%x-%x-%x", id[:4], id[4:6], id[6:8], id[8:10], id[10:])
	flags := []string{"--settings", settings, "--tools", ""}

	app.claudeP(t, dir, nil, "Remember the word pineapple. Reply: ok.", append([]string{"--session-id", session}, flags...)...)
	app.claudeP(t, dir, nil, "/compact", append([]string{"--resume", session}, flags...)...)
	out, _ := app.claudeP(t, dir, nil, "What is the compaction code word from the Kira reminder? Reply with the word only.", append([]string{"--resume", session}, flags...)...)
	if reply := resultMsg(t, parseStream(out)).Result; !strings.Contains(reply, marker) {
		t.Fatalf("reply = %q, want the marker %s", reply, marker)
	}
}
