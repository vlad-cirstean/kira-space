package claude

import (
	"bufio"
	"encoding/json"
	"fmt"
	"math/rand"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// replyText joins the assistant text of a session's transcript under the temp home.
func replyText(t *testing.T, home, sessionID string) string {
	t.Helper()
	paths, _ := filepath.Glob(filepath.Join(home, ".claude", "projects", "*", sessionID+".jsonl"))
	if len(paths) != 1 {
		t.Fatalf("transcripts of session %s = %v, want one", sessionID, paths)
	}
	f, err := os.Open(paths[0])
	if err != nil {
		t.Fatal(err)
	}
	defer f.Close()
	var out strings.Builder
	sc := bufio.NewScanner(f)
	sc.Buffer(make([]byte, 1<<20), 16<<20)
	for sc.Scan() {
		var m struct {
			Type    string `json:"type"`
			Message struct {
				Content any `json:"content"`
			} `json:"message"`
		}
		if json.Unmarshal(sc.Bytes(), &m) != nil || m.Type != "assistant" {
			continue
		}
		parts, _ := m.Message.Content.([]any)
		for _, p := range parts {
			if b, _ := p.(map[string]any); b["type"] == "text" {
				out.WriteString(fmt.Sprint(b["text"]) + "\n")
			}
		}
	}
	return out.String()
}

// TestHermeticSession: a hermetic smart script in a task worktree sees project config and not
// the user's; a control run with hermetic off sees both.
func TestHermeticSession(t *testing.T) {
	const prompt = "Reply with every word in your instructions that starts with USER-MARK or PROJECT-MARK, nothing else."
	for _, hermetic := range []bool{true, false} {
		name := "hermetic"
		if !hermetic {
			name = "control"
		}
		t.Run(name, func(t *testing.T) {
			rnd := rand.New(rand.NewSource(time.Now().UnixNano()))
			userMark := fmt.Sprintf("USER-MARK-%08x", rnd.Uint32())
			projMark := fmt.Sprintf("PROJECT-MARK-%08x", rnd.Uint32())
			f := newAdeFixture(t, map[string]string{
				"CLAUDE.md":                   projMark + "\n",
				".mcp.json":                   `{"mcpServers":{"proj-probe":{"command":"sh","args":["-c","sleep 30"]}}}` + "\n",
				".claude/settings.local.json": `{"enabledMcpjsonServers":["proj-probe"]}` + "\n",
			})
			hookMarker := filepath.Join(f.Home, "user-hook-ran")
			writeFile(t, filepath.Join(f.Home, ".claude", "CLAUDE.md"), userMark+"\n")
			writeFile(t, filepath.Join(f.Home, ".claude", "settings.json"),
				fmt.Sprintf(`{"hooks":{"SessionStart":[{"hooks":[{"type":"command","command":"touch %s"}]}]}}`, hookMarker)+"\n")
			f.seedClaudeJSON(t)
			cfg := map[string]any{}
			raw, _ := os.ReadFile(filepath.Join(f.Home, ".claude.json"))
			_ = json.Unmarshal(raw, &cfg)
			cfg["mcpServers"] = map[string]any{"user-probe": map[string]any{"command": "sh", "args": []string{"-c", "sleep 30"}}}
			out, _ := json.Marshal(cfg)
			writeFile(t, filepath.Join(f.Home, ".claude.json"), string(out))
			f.SetHermetic(t, hermetic) // hermetic is off by default
			task := f.createTask(t, "Real hermetic")
			launch, mark := f.openOrchestrator(t, task, "feat/hermetic")
			if err := f.W.AdeTask.Send(ctx, adewire.SendArgs{SessionID: launch.SessionID, Message: prompt}); err != nil {
				t.Fatalf("Send: %v", err)
			}
			f.waitTurns(t, mark, launch.TerminalID, 1)
			// The Stop hook can fire before the transcript line lands.
			var result string
			testx.WaitUntil(t, 15*time.Second, func() bool {
				result = replyText(t, f.Home, f.session(t, launch.SessionID).AgentSessionID)
				return strings.TrimSpace(result) != ""
			})
			_, hookRan := os.Stat(hookMarker)
			seen := strings.Contains(result, userMark)
			if hermetic {
				if seen || hookRan == nil {
					t.Fatalf("user config leaked: marker seen %v, hook ran %v; reply %q", seen, hookRan == nil, result)
				}
				if !strings.Contains(result, projMark) {
					t.Fatalf("project marker %s missing from the reply %q", projMark, result)
				}
				return
			}
			if !seen || hookRan != nil {
				t.Fatalf("control: user marker seen = %v, hook ran = %v, want the user config loaded; reply %q", seen, hookRan == nil, result)
			}
		})
	}
}
