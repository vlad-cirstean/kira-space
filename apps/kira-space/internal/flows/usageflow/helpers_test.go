package usageflow_test

import (
	"context"
	"encoding/json"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"regexp"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/agentusage"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
	"github.com/kirathecat/kira-studio/internal/testx"
)

const waitFor = 20 * time.Second

// tmpDirs holds the TMPDIR of each app's backend, which the shim it writes has to see too.
var tmpDirs sync.Map

var settingsArg = regexp.MustCompile(`--settings '([^']+)'`)

// launch composes a claude launch like Terminal.Open and returns the settings document and the
// shell's env.
func launch(t *testing.T, app *wireapp.App, terminalID, cwd string) (doc map[string]any, settingsPath string, env []string) {
	t.Helper()
	res := hooks(t, app, testseam.AgentHooksArgs{Provider: "claude", TerminalID: terminalID, Cwd: cwd, Command: "claude"})
	command, env := res.Command, res.Env
	m := settingsArg.FindStringSubmatch(command)
	if m == nil || len(env) == 0 {
		t.Fatalf("no --settings or env in %q", command)
	}
	raw, err := os.ReadFile(m[1])
	if err != nil {
		t.Fatal(err)
	}
	if err := json.Unmarshal(raw, &doc); err != nil {
		t.Fatal(err)
	}
	return doc, m[1], env
}

// hooks composes a launch's hooks; an empty TerminalID only reads the status.
func hooks(t *testing.T, app *wireapp.App, args testseam.AgentHooksArgs) testseam.AgentHooksResult {
	t.Helper()
	res, err := app.Test.AgentHooks(context.Background(), args)
	if err != nil {
		t.Fatalf("AgentHooks %+v: %v", args, err)
	}
	return res
}

// statusLineCommand is the statusLine.command string of a settings document ("" when absent).
func statusLineCommand(doc map[string]any) string {
	sl, _ := doc["statusLine"].(map[string]any)
	c, _ := sl["command"].(string)
	return c
}

// runStatusLine runs the settings document's statusLine command with payload on stdin, as Claude
// Code does, returning stdout.
func runStatusLine(t *testing.T, app *wireapp.App, doc map[string]any, env []string, payload string) string {
	t.Helper()
	cmdText := statusLineCommand(doc)
	if cmdText == "" {
		t.Fatalf("no statusLine in %v", doc)
	}
	cmd := exec.Command("sh", "-c", cmdText)
	for name, value := range app.Dirs.Env() {
		cmd.Env = append(cmd.Env, name+"="+value)
	}
	tmp, _ := tmpDirs.Load(app)
	cmd.Env = append(append(cmd.Env, "TMPDIR="+tmp.(string)), env...)
	cmd.Stdin = strings.NewReader(payload)
	out, err := cmd.Output()
	if err != nil {
		t.Fatalf("statusLine command: %v", err)
	}
	return string(out)
}

// payload is a statusline document; five and seven are used_percentage, resets are epoch seconds.
func payload(five float64, fiveReset int64, seven float64, sevenReset int64) string {
	return fmt.Sprintf(`{"model":{"id":"x"},"rate_limits":{"five_hour":{"used_percentage":%v,"resets_at":%d},"seven_day":{"used_percentage":%v,"resets_at":%d}}}`,
		five, fiveReset, seven, sevenReset)
}

func in(d time.Duration) int64 { return time.Now().Add(d).Unix() }

func usage(t *testing.T, app *wireapp.App) agentusage.Snapshot {
	t.Helper()
	snap, err := app.W.AgentUsageSvc.Get()
	if err != nil {
		t.Fatal(err)
	}
	return snap
}

func waitState(t *testing.T, app *wireapp.App, pred func(agentusage.Snapshot) bool) agentusage.Snapshot {
	t.Helper()
	var last agentusage.Snapshot
	testx.WaitUntil(t, waitFor, func() bool {
		last = usage(t, app)
		return pred(last)
	})
	return last
}

func setUsage(t *testing.T, app *wireapp.App, on bool) {
	t.Helper()
	p := model.AgentPatch{UsageEnabled: &on}
	if _, err := app.W.Settings.Set(bridge.SettingsSetArgs{Patch: model.SettingsPatch{Agent: &p}}); err != nil {
		t.Fatalf("Settings.Set: %v", err)
	}
}

// newApp boots the app with TMPDIR per test so the shim's throttle stamps never cross tests. The
// backend gets no CLAUDE_CONFIG_DIR, so the isolated HOME supplies the statusline.
func newApp(t *testing.T, opts ...wireapp.Opt) *wireapp.App {
	t.Helper()
	tmp := t.TempDir()
	app := wireapp.New(t, append(opts, wireapp.WithEnv("TMPDIR", tmp))...)
	tmpDirs.Store(app, tmp)
	return app
}

func writeFile(t *testing.T, path, content string) {
	t.Helper()
	if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(path, []byte(content), 0o644); err != nil {
		t.Fatal(err)
	}
}
