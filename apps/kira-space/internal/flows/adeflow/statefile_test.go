package adeflow_test

import (
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/agentsandbox"
	"github.com/kirathecat/kira-studio/internal/agentsandbox/sandboxtest"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
)

func revOf(doc map[string]any) int {
	n, _ := doc["rev"].(int)
	return n
}

// state.yaml follows the board: a branch made via git exec reaches the file with its prepare
// status; an agent's edit is restored.
func TestDetailsStateFile(t *testing.T) {
	f := newRemoveFixture(t, []fakeagent.Action{{MCP: []fakeagent.MCPCall{stateCall("steps.set", map[string]any{"steps": []any{map[string]any{"name": "Seed"}}})}}, {WaitFile: filepath.Join(t.TempDir(), "never")}})
	hasBranch := func(name string) func(map[string]any) bool {
		return func(d map[string]any) bool {
			repos, _ := d["repos"].([]any)
			for _, r := range repos {
				row, _ := r.(map[string]any)
				if row["branch"] == name && row["prepare"] == "ready" {
					return true
				}
			}
			return false
		}
	}
	// The agent session starts the writer that follows the board.
	f.start(t, "feat/state")
	first := stateYAML(t, f.app, f.task.ID, hasBranch("feat/state"))
	task, _ := first["task"].(map[string]any)
	if task["id"] != f.task.ID {
		t.Fatalf("state.yaml task = %v, want %s", task, f.task.ID)
	}
	f.agentCreate(t, "web", "feat/state2")
	ready := stateYAML(t, f.app, f.task.ID, hasBranch("feat/state2"))
	if revOf(ready) <= revOf(first) {
		t.Fatalf("rev %d after the change, was %d: want it to grow", revOf(ready), revOf(first))
	}

	folder := dfFolder(t, f.app, f.task.ID)
	// Settled: two reads with no board change between them hold the same rev (byte-equal skip).
	again := stateYAML(t, f.app, f.task.ID, nil)
	if revOf(again) != revOf(stateYAML(t, f.app, f.task.ID, nil)) {
		t.Fatal("rev moved with no change")
	}

	// Agent edit: Kira owns the file, a submit restores it.
	before := dfRead(t, folder, "state.yaml")
	dfWrite(t, folder, "state.yaml", "rev: 999\nhacked: true\n")
	dfSync(t, f.app, f.task.ID, "state.yaml")
	if got := dfRead(t, folder, "state.yaml"); strings.Contains(got, "hacked") || got != before {
		t.Fatalf("state.yaml after an agent edit and submit:\n%s\nwant Kira's bytes back", got)
	}
}

// state.yaml carries the title, done, the standing sandbox denial and accepted agent saves, each
// only while there is something to say.
func TestDetailsStateTaskFields(t *testing.T) {
	fake := &sandboxtest.Fake{Dir: t.TempDir()}
	f := newSupFixture(t, []fakeagent.Action{{WaitFile: filepath.Join(t.TempDir(), "never")}}, flowharness.WithSandbox(fake))
	f.start(t)
	task := func(d map[string]any) map[string]any {
		m, _ := d["task"].(map[string]any)
		return m
	}
	wait := func(ok func(map[string]any) bool) map[string]any {
		return stateYAML(t, f.app, f.task.ID, ok)
	}
	first := wait(func(d map[string]any) bool { return task(d)["title"] == "Supervised" })
	for _, key := range []string{"done", "sandboxDenial"} {
		if _, ok := task(first)[key]; ok {
			t.Fatalf("task.%s on a new task: %v", key, task(first))
		}
	}
	if _, ok := first["fileSaves"]; ok {
		t.Fatalf("fileSaves before any save: %v", first["fileSaves"])
	}

	title, done := "Renamed", true
	patch := adewire.TaskPatch{Title: &title, Done: &done, Sandbox: &adewire.LaunchSandbox{
		Access: adewire.SandboxWrite, Network: adewire.SandboxNetworkAllowlist, Hosts: []string{"example.com"},
	}}
	if _, err := f.app.W.AdeTask.UpdateTask(ctx, adewire.UpdateTaskArgs{TaskID: f.task.ID, Patch: patch}); err != nil {
		t.Fatalf("UpdateTask: %v", err)
	}
	wait(func(d map[string]any) bool { return task(d)["title"] == title && task(d)["done"] == true })

	spawnUnderSandbox(t, f, fake, "helper")
	var run string
	testx.WaitUntil(t, waitFor, func() bool { run = fake.WatchedRun(); return run != "" })
	if !fake.Inject(run, agentsandbox.Denial{Op: "network", Target: "evil.test:443"}) {
		t.Fatal("denial not injected")
	}
	denied := wait(func(d map[string]any) bool { return task(d)["sandboxDenial"] != nil })
	denial, _ := task(denied)["sandboxDenial"].(map[string]any)
	if denial["op"] != "network" || denial["target"] != "evil.test:443" || denial["at"] == nil {
		t.Fatalf("sandboxDenial = %v", denial)
	}
	if err := f.app.W.AdeTask.AckSandboxDenial(ctx, adewire.AckSandboxDenialArgs{TaskID: f.task.ID}); err != nil {
		t.Fatalf("AckSandboxDenial: %v", err)
	}
	wait(func(d map[string]any) bool { _, ok := task(d)["sandboxDenial"]; return !ok })

	folder := dfFolder(t, f.app, f.task.ID)
	dfWrite(t, folder, "handovers/draft-build.md", "built\n")
	dfSync(t, f.app, f.task.ID, "handovers/draft-build.md")
	wait(func(d map[string]any) bool {
		saves, _ := d["fileSaves"].([]any)
		if len(saves) != 1 {
			return false
		}
		save, _ := saves[0].(map[string]any)
		return save["path"] == "handovers/draft-build.md" && save["at"] != nil
	})

	if _, err := os.Stat(filepath.Join(folder, "task.yaml")); !os.IsNotExist(err) {
		t.Fatalf("task.yaml stat = %v, want none", err)
	}
}
