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

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/internal/scriptruns"
	"github.com/kirathecat/kira-studio/internal/scripts"
	"github.com/kirathecat/kira-studio/internal/testx"
)

func initServers(t *testing.T, tee string) (servers []string, result string) {
	t.Helper()
	f, err := os.Open(tee)
	if err != nil {
		t.Fatal(err)
	}
	defer f.Close()
	sc := bufio.NewScanner(f)
	sc.Buffer(make([]byte, 1<<20), 16<<20)
	for sc.Scan() {
		var m struct {
			Type       string `json:"type"`
			Subtype    string `json:"subtype"`
			Result     string `json:"result"`
			MCPServers []struct {
				Name string `json:"name"`
			} `json:"mcp_servers"`
		}
		if json.Unmarshal(sc.Bytes(), &m) != nil {
			continue
		}
		switch {
		case m.Type == "system" && m.Subtype == "init":
			servers = nil
			for _, s := range m.MCPServers {
				servers = append(servers, s.Name)
			}
		case m.Type == "result":
			result = m.Result
		}
	}
	return servers, result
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
			br, err := f.W.AdeTask.SetTaskBranch(ctx, adewire.SetTaskBranchArgs{BranchID: f.branchRow(t, task.ID).ID, Name: "feat/hermetic"})
			if err != nil {
				t.Fatalf("SetTaskBranch: %v", err)
			}
			rec, err := f.W.CustomScripts.Create(bridge.CustomScriptsCreateArgs{Fields: scripts.CustomScriptFields{
				Name: "real", Kind: scripts.KindSmart, Command: prompt, Color: "blue", UseAdeDir: true,
				Smart: &scripts.Smart{Model: claudeModel, MaxBudgetUSD: 0.25, Timeout: "3m", Tools: []string{"Read"}},
			}})
			if err != nil {
				t.Fatalf("Create: %v", err)
			}
			args := scriptruns.RunArgs{ScriptID: rec.ID, TaskID: task.ID, BranchID: br.ID}
			pv, err := f.W.ScriptRuns.Preview(args)
			if err != nil {
				t.Fatalf("Preview: %v", err)
			}
			started, err := f.W.ScriptRuns.Start(scriptruns.StartArgs{RunArgs: args, Hash: pv.Hash})
			if err != nil {
				t.Fatalf("Start: %v", err)
			}
			var run scriptruns.Run
			testx.WaitUntil(t, testTimeout, func() bool {
				run, _ = f.W.ScriptRuns.Get(scriptruns.IDArgs{ID: started.RunID})
				return run.State != "running"
			})
			log := ""
			if page, err := f.W.ScriptRuns.ReadLog(scriptruns.ReadLogArgs{ID: started.RunID}); err == nil {
				for _, c := range page.Chunks {
					log += c.Text + "\n"
				}
			}
			if run.State != "done" {
				t.Fatalf("run = %+v, want done (login works); log:\n%s", run, tail(log, 1500))
			}
			servers, result := initServers(t, f.tee)
			has := func(n string) bool {
				for _, s := range servers {
					if s == n {
						return true
					}
				}
				return false
			}
			_, hookRan := os.Stat(hookMarker)
			seen := strings.Contains(result+log, userMark)
			if hermetic {
				if !has("proj-probe") || !has("kira-space") || has("user-probe") {
					t.Fatalf("MCP servers = %v, want proj-probe and kira-space, not user-probe", servers)
				}
				if seen || hookRan == nil {
					t.Fatalf("user config leaked: marker seen %v, hook ran %v; servers %v; result %q; log:\n%s", seen, hookRan == nil, servers, result, tail(log, 2500))
				}
				if !strings.Contains(result+log, projMark) {
					t.Fatalf("project marker %s missing from the reply; log:\n%s", projMark, tail(log, 1500))
				}
				return
			}
			if !has("user-probe") || !seen {
				t.Fatalf("control: servers = %v, user marker seen = %v, want the user config loaded", servers, seen)
			}
		})
	}
}
