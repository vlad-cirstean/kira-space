package adeflow_test

import (
	"os"
	"path/filepath"
	"slices"
	"sort"
	"strconv"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/shell"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// Contract ade-details-watch: tests/ui/ade-v2-details-watch.spec.ts reads these and runs the same
// scenario through the UI.

const dwScenario = "ade-details-watch"

type fileErr struct {
	path, msg string
	line      int
}

// dwErrors is the fileErrors section of the state file.
func dwErrors(t *testing.T, f *brFixture) []fileErr {
	t.Helper()
	doc := stateYAML(t, f.app, f.task.ID, nil)
	list, _ := doc["fileErrors"].([]any)
	var out []fileErr
	for _, e := range list {
		m := e.(map[string]any)
		fe := fileErr{path: m["path"].(string), msg: m["error"].(string)}
		fe.line, _ = m["line"].(int)
		out = append(out, fe)
	}
	return out
}

func dwErrorOf(t *testing.T, f *brFixture, path string) (fileErr, bool) {
	t.Helper()
	for _, e := range dwErrors(t, f) {
		if e.path == path {
			return e, true
		}
	}
	return fileErr{}, false
}

func dwWaitError(t *testing.T, f *brFixture, path string) fileErr {
	t.Helper()
	var got fileErr
	testx.WaitUntil(t, waitFor, func() bool {
		e, ok := dwErrorOf(t, f, path)
		got = e
		return ok
	})
	return got
}

func dwWaitNoError(t *testing.T, f *brFixture, path string) {
	t.Helper()
	testx.WaitUntil(t, waitFor, func() bool {
		_, ok := dwErrorOf(t, f, path)
		return !ok
	})
}

// dwNotes writes another agent's note, then a newer user note; returns the older and newer rels.
func dwNotes(t *testing.T, app *flowharness.App, taskID, folder, agentBody string) (older, newer string) {
	t.Helper()
	older = "notes/20261101T100000-s2.md"
	dfWrite(t, folder, older, agentBody)
	if reply := dfSyncAs(t, app, taskID, "session-2", older); !strings.HasPrefix(reply, "accepted 1, invalid 0") {
		t.Fatalf("session-2 note reply = %q", reply)
	}
	const newBody = "Newer note."
	if _, err := app.W.AdeTask.AddNote(ctx, adewire.AddNoteArgs{TaskID: taskID, Body: newBody}); err != nil {
		t.Fatal(err)
	}
	for _, rel := range dfNotes(t, folder) {
		if dfRead(t, folder, rel) == newBody {
			newer = rel
		}
	}
	if newer == "" {
		t.Fatalf("notes = %v, want the newer note", dfNotes(t, folder))
	}
	return older, newer
}

// dwChange writes files in path order, as the agent saves them; an empty body deletes.
func dwChange(t *testing.T, folder string, files map[string]string) {
	t.Helper()
	rels := make([]string, 0, len(files))
	for rel := range files {
		rels = append(rels, rel)
	}
	sort.Strings(rels)
	for _, rel := range rels {
		if files[rel] == "" {
			_ = os.Remove(filepath.Join(folder, rel))
			continue
		}
		dfWrite(t, folder, rel, files[rel])
	}
}

func dwHold(t *testing.T) string {
	t.Helper()
	gate := filepath.Join(t.TempDir(), "gate")
	t.Cleanup(func() { _ = os.WriteFile(gate, nil, 0o644) })
	return gate
}

func TestDetailsWatch(t *testing.T) {
	gate := dwHold(t)
	hold := []fakeagent.Action{{WaitFile: gate, Name: "done"}}
	f := newBRFixture(t, hold, false)
	app := f.app
	folder := dfFolder(t, app, f.task.ID)
	const olderBody = "Agent note."
	older, newer := dwNotes(t, app, f.task.ID, folder, olderBody)

	// 1. The session saves four files with no call.
	f.start(t, "feat/api-watch")
	waitSession(t, app, f.sid, "running")
	dwChange(t, folder, map[string]string{
		"handovers/draft-step.md": "Draft v1.",
		newer:                     "Newer note, edited.",
		"links.yaml":              "links:\n  - {kind: doc\n",
		older:                     "Agent note, edited.",
	})

	testx.WaitUntil(t, waitFor, func() bool {
		var body string
		for _, h := range handovers(t, app, f.task.ID) {
			if h.State == "draft" && h.Body == "Draft v1." {
				body = h.Body
			}
		}
		return body != "" && dfRead(t, folder, newer) == "Newer note, edited."
	})
	testx.WaitUntil(t, waitFor, func() bool {
		for _, h := range dfHandoverBodies(t, app, f.task.ID) {
			if h == "note: Newer note, edited." {
				return true
			}
		}
		return false
	})
	// 2. An invalid file is a state error mid-fix: no banner.
	links := dwWaitError(t, f, "links.yaml")
	if links.line == 0 || links.msg == "" {
		t.Fatalf("links.yaml error = %+v, want a message with a line", links)
	}
	if e, ok := dwErrorOf(t, f, older); ok {
		t.Fatalf("older note error = %+v, want none", e)
	}
	testx.WaitUntil(t, waitFor, func() bool {
		return slices.Contains(dfHandoverBodies(t, app, f.task.ID), "note: Agent note, edited.")
	})
	if !dfNoApproval(t, app) {
		t.Fatal("an approval is open for another agent's note edit")
	}
	app.Contract(t, dwScenario, "AdeTaskService.Handovers#applied", adewire.HandoversResult{Handovers: handovers(t, app, f.task.ID)}, dfMask)

	// 3. The agent fixes the file: the error clears.
	dfWrite(t, folder, "links.yaml", "links:\n  - {kind: doc, title: Design notes, ref: docs/design.md}\n")
	dwWaitNoError(t, f, "links.yaml")
	if a, ok := findArtifact(artifactsOf(t, app, f.task.ID), "doc", "Design notes"); !ok || a.Source != "agent" {
		t.Fatalf("artifacts = %+v, want the agent's doc link", artifactsOf(t, app, f.task.ID).Artifacts)
	}

	// 4. The run ends: the watcher stops; a later save applies nothing.
	_ = os.WriteFile(gate, nil, 0o644)
	waitSession(t, app, f.sid, "stopped")
	stateYAML(t, app, f.task.ID, func(d map[string]any) bool {
		errs, ok := d["fileErrors"].([]any)
		return ok && len(errs) == 0
	})
	time.Sleep(3 * duQuiet) // the release stops the watcher aside from the session state
	dfWrite(t, folder, newer, "Saved after the run.")
	time.Sleep(3 * 300 * time.Millisecond)
	if got := dfRead(t, folder, newer); got != "Saved after the run." {
		t.Fatalf("note file = %q", got)
	}
	if slices.Contains(dfHandoverBodies(t, app, f.task.ID), "note: Saved after the run.") {
		t.Fatalf("chain = %q, want the late save unapplied", dfHandoverBodies(t, app, f.task.ID))
	}
}

// An edit of another agent's older proof lands as the current revision.
func TestDetailsWatchProofEdits(t *testing.T) {
	gate := dwHold(t)
	f := newBRFixture(t, []fakeagent.Action{{WaitFile: gate, Name: "done"}}, false)
	app := f.app
	folder := dfFolder(t, app, f.task.ID)
	proofs := func(n int) []adewire.TaskProof {
		var got []adewire.TaskProof
		testx.WaitUntil(t, waitFor, func() bool {
			got = taskProofs(t, app, f.task.ID)
			return len(got) == n
		})
		return got
	}
	// Another agent (session-2) made the first proof.
	writeProof(t, folder, "first", "First", "markdown", "table")
	if reply := dfSyncAs(t, app, f.task.ID, "session-2", "proofs/first/proof.md"); !strings.HasPrefix(reply, "accepted 1") {
		t.Fatalf("session-2 proof reply = %q", reply)
	}
	proofs(1)
	f.start(t, "feat/api-watch")
	waitSession(t, app, f.sid, "running")
	writeProof(t, folder, "second", "Second", "markdown", "table")
	proofs(2)

	// The older proof is another agent's: the edit lands, no error.
	writeProof(t, folder, "first", "First", "table")
	testx.WaitUntil(t, waitFor, func() bool {
		for _, p := range taskProofs(t, app, f.task.ID) {
			if p.Slug == "first" && len(p.Steps) == 1 {
				return true
			}
		}
		return false
	})
	if e, ok := dwErrorOf(t, f, "proofs/first/proof.md"); ok {
		t.Fatalf("older proof error = %+v, want none", e)
	}
	writeProof(t, folder, "second", "Second", "table")
	testx.WaitUntil(t, waitFor, func() bool {
		for _, p := range taskProofs(t, app, f.task.ID) {
			if p.Slug == "second" && len(p.Steps) == 1 {
				return true
			}
		}
		return false
	})
	if _, ok := dwErrorOf(t, f, "proofs/second/proof.md"); ok {
		t.Fatal("the newest proof reports an error")
	}
	if !dfNoApproval(t, app) {
		t.Fatal("an approval is open for proof edits")
	}
	_ = os.WriteFile(gate, nil, 0o644)
	waitSession(t, app, f.sid, "stopped")
}

// A fileErrors entry for a removed path clears on the next pass.
func TestDetailsWatchGonePathClears(t *testing.T) {
	gate := dwHold(t)
	f := newBRFixture(t, []fakeagent.Action{{WaitFile: gate, Name: "done"}}, false)
	folder := dfFolder(t, f.app, f.task.ID)
	f.start(t, "feat/api-watch")
	waitSession(t, f.app, f.sid, "running")

	dfWrite(t, folder, "proofs/Orders_1/proof.md", "x")
	e := dwWaitError(t, f, "proofs/Orders_1/")
	if !strings.Contains(e.msg, "rename it") {
		t.Fatalf("hint error = %q", e.msg)
	}
	if err := os.RemoveAll(filepath.Join(folder, "proofs", "Orders_1")); err != nil {
		t.Fatal(err)
	}
	dwWaitNoError(t, f, "proofs/Orders_1/")
	_ = os.WriteFile(gate, nil, 0o644)
	waitSession(t, f.app, f.sid, "stopped")
}

// dwTwo is an orchestrator and a spawned agent live on one task, held open until the test ends.
func dwTwo(t *testing.T) (f *brFixture, folder, termA, termB string) {
	t.Helper()
	gate := dwHold(t)
	sup := newSupFixture(t, []fakeagent.Action{{WaitFile: gate, Name: "done"}})
	a := sup.start(t)
	wt := branchOf(t, board(t, sup.app), sup.task.ID, sup.repoID).Worktree
	if _, err := sup.app.W.AdeBoard.LaunchAgent(ctx, sup.orch, agentmcp.LaunchAgentArgs{Name: "helper", Worktree: wt, Prompt: "help"}); err != nil {
		t.Fatalf("agent.spawn: %v", err)
	}
	var b adewire.Session
	testx.WaitUntil(t, waitFor, func() bool {
		listed, err := sup.app.W.AdeTask.Sessions(ctx)
		if err != nil {
			t.Fatal(err)
		}
		for _, s := range listed.Sessions {
			if s.Name == "helper" && s.State == "running" {
				b = s
				return true
			}
		}
		return false
	})
	f = &brFixture{app: sup.app, task: sup.task}
	return f, dfFolder(t, f.app, f.task.ID), a.TerminalID, b.TerminalID
}

func dwTool(f *brFixture, terminal, id string, ev harness.EventKind) {
	f.app.W.Tracker.HandleEvent(harness.AgentEvent{TerminalID: terminal, Event: ev, ToolName: "Bash", ToolUseID: id})
}

func dwWaitNote(t *testing.T, f *brFixture, body string) adewire.Handover {
	t.Helper()
	var got adewire.Handover
	testx.WaitUntil(t, waitFor, func() bool {
		for _, h := range handovers(t, f.app, f.task.ID) {
			if h.Body == body {
				got = h
				return true
			}
		}
		return false
	})
	return got
}

// Two open tool windows leave the author unknown; the save still lands.
func TestDetailsWatchTwoWriters(t *testing.T) {
	f, folder, a, b := dwTwo(t)
	dwTool(f, a, "a1", harness.EventToolStart)
	dwTool(f, b, "b1", harness.EventToolStart)
	dfWrite(t, folder, "notes/20261101T100000-two.md", "Saved while two ran.")

	note := dwWaitNote(t, f, "Saved while two ran.")
	if note.Source != "agent" || note.SessionID != "" {
		t.Fatalf("note = %+v, want an agent's with no session", note)
	}
	if errs := dwErrors(t, f); len(errs) != 0 {
		t.Fatalf("fileErrors = %+v, want none", errs)
	}
}

// A save outside every tool window stays unapplied and state.yaml says so.
func TestDetailsWatchOutsideSave(t *testing.T) {
	f, folder, a, b := dwTwo(t)
	for term, id := range map[string]string{a: "a1", b: "b1"} {
		dwTool(f, term, id, harness.EventToolStart)
		dwTool(f, term, id, harness.EventToolEnd)
	}
	time.Sleep(4 * time.Second) // past the grace a finished call keeps
	const rel, body = "notes/20261101T100000-out.md", "Saved between calls."
	dfWrite(t, folder, rel, body)

	if e := dwWaitError(t, f, rel); !strings.Contains(e.msg, "not applied") {
		t.Fatalf("error = %+v", e)
	}
	if slices.Contains(dfHandoverBodies(t, f.app, f.task.ID), "note: "+body) {
		t.Fatal("an outside save applied")
	}

	dwTool(f, a, "a2", harness.EventToolStart)
	dfWrite(t, folder, rel, body)
	if note := dwWaitNote(t, f, body); note.Source != "agent" || note.SessionID == "" {
		t.Fatalf("note = %+v, want the session with the open call", note)
	}
	dwWaitNoError(t, f, rel)
}

// A draft saved just before the finish is in the forwarded message.
func TestDetailsWatchFinishHasDraft(t *testing.T) {
	gate := dwHold(t)
	f := newBRFixture(t, []fakeagent.Action{{WaitFile: gate, Name: "done"}}, false)
	f.start(t, "feat/api-watch")
	waitSession(t, f.app, f.sid, "running")
	folder := dfFolder(t, f.app, f.task.ID)
	orch := agentmcp.SpaceCall{TaskID: f.task.ID, Role: agentmcp.RoleOrchestrator}
	step := agentmcp.SpaceCall{TaskID: f.task.ID, Role: agentmcp.RoleStep}
	board := f.app.W.AdeBoard
	if _, err := board.SetSteps(ctx, orch, []agentmcp.StepEntry{{Name: "Ship"}}); err != nil {
		t.Fatal(err)
	}
	if _, err := board.EnterStep(ctx, orch, "Ship"); err != nil {
		t.Fatal(err)
	}

	dfWrite(t, folder, "handovers/draft-Ship.md", "Ready to ship.")
	if _, err := board.FinishStep(ctx, step, agentmcp.FinishStepArgs{Outcome: "done"}); err != nil {
		t.Fatal(err)
	}
	tl, err := f.app.W.AdeTask.Timeline(ctx, adewire.TaskArgs{TaskID: f.task.ID})
	if err != nil {
		t.Fatal(err)
	}
	for _, e := range tl.Events {
		if e.FinishOf != "" && strings.Contains(e.Text, "Ready to ship.") {
			return
		}
	}
	t.Fatalf("events = %+v, want a forwarded finish with the draft", tl.Events)
}

// Nine live watchers apply their saves: no cap (macOS had 8).
func TestDetailsWatchBeyondEight(t *testing.T) {
	const tasks = 9
	gate := dwHold(t)
	hold := []fakeagent.Action{{WaitFile: gate, Name: "done"}}
	f := newBRFixture(t, hold, false)
	app := f.app
	ids := []string{f.task.ID}
	for i := 1; i < tasks; i++ {
		ids = append(ids, createTask(t, app, "Fix login "+strconv.Itoa(i), f.api).ID)
	}
	var launches []adewire.Launch
	for i, id := range ids {
		l := app.LaunchAgentOn(t, id, f.api, "feat/api-watch-"+strconv.Itoa(i))
		app.OpenLaunch(t, l)
		launches = append(launches, l)
	}
	for i, id := range ids {
		waitSession(t, app, launches[i].SessionID, "running")
		dwChange(t, dfFolder(t, app, id), map[string]string{"handovers/draft-step.md": "Draft v1."})
	}
	for _, id := range ids {
		testx.WaitUntil(t, waitFor, func() bool {
			for _, h := range handovers(t, app, id) {
				if h.State == "draft" && h.Body == "Draft v1." {
					return true
				}
			}
			return false
		})
	}
}

// Edits of Kira's own files are put back, with an open tool call or none; the draft lands.
func TestDetailsWatchKiraFilesRestored(t *testing.T) {
	gate := dwHold(t)
	f := newBRFixture(t, []fakeagent.Action{{WaitFile: gate, Name: "done"}}, false)
	app := f.app
	f.start(t, "feat/api-watch")
	waitSession(t, app, f.sid, "running")
	folder := dfFolder(t, app, f.task.ID)
	rels := []string{"README.md", "state.yaml"}
	want := map[string]string{}
	testx.WaitUntil(t, waitFor, func() bool {
		for _, rel := range rels {
			raw, err := os.ReadFile(filepath.Join(folder, rel))
			if err != nil {
				return false
			}
			want[rel] = string(raw)
		}
		return true
	})
	tamper := func() {
		for _, rel := range rels {
			dfWrite(t, folder, rel, "mine\n")
		}
	}
	// state.yaml may move on its own, so what counts is that the edit is gone.
	restored := func() {
		testx.WaitUntil(t, waitFor, func() bool {
			state := dfRead(t, folder, "state.yaml")
			return dfRead(t, folder, "README.md") == want["README.md"] && state != "mine\n" && strings.Contains(state, "\nrev: ")
		})
	}

	sessions, err := app.W.AdeTask.Sessions(ctx)
	if err != nil {
		t.Fatal(err)
	}
	var term string
	for _, s := range sessions.Sessions {
		if s.ID == f.sid {
			term = s.TerminalID
		}
	}
	dwTool(f, term, "a1", harness.EventToolStart)
	tamper()
	dfWrite(t, folder, "handovers/draft-step.md", "Draft v1.")
	testx.WaitUntil(t, waitFor, func() bool {
		return slices.ContainsFunc(handovers(t, app, f.task.ID), func(h adewire.Handover) bool { return h.State == "draft" && h.Body == "Draft v1." })
	})
	restored()

	dwTool(f, term, "a1", harness.EventToolEnd)
	time.Sleep(4 * time.Second) // past the grace a finished call keeps
	tamper()
	restored()
	if errs := dwErrors(t, f); len(errs) != 0 {
		t.Fatalf("fileErrors = %+v, want none", errs)
	}
	_ = os.WriteFile(gate, nil, 0o644)
	waitSession(t, app, f.sid, "stopped")
}

// A launch denies the edit tools on Kira's files in the task folder and its children's; the folder
// itself stays allowed. Behind a symlink (macOS /var) the rules name both spellings.
func TestDetailsWatchLaunchDenies(t *testing.T) {
	t.Run("plain", launchDenies)
	t.Run("symlinked root", func(t *testing.T) {
		base := t.TempDir()
		real, link := filepath.Join(base, "r"), filepath.Join(base, "l")
		if err := os.Mkdir(real, 0o700); err != nil {
			t.Fatal(err)
		}
		if err := os.Symlink(real, link); err != nil {
			t.Fatal(err)
		}
		t.Setenv("TMPDIR", link)
		launchDenies(t)
	})
}

func launchDenies(t *testing.T) {
	f := newORFixture(t, nil, nil)
	f.app.WindowMgr.OpenWindow(shell.WindowRecord{Key: sessionWindow})
	f.orch = createTask(t, f.app, "Top", f.api)
	childID := f.spawnApproved(t, createArgs("Child", "manual", "brief", agentmcp.CreateTaskRepo{Repo: "api"}))
	launch := f.app.LaunchAgentOn(t, f.orch.ID, f.api, "feat/api-orch")
	// The agent may be given the folder as Kira joins it or as DetailsFolder resolves it.
	spellings := func(id string) []string {
		return []string{
			filepath.ToSlash(filepath.Join(f.app.SpaceHome, "tasks", id)),
			filepath.ToSlash(dfFolder(t, f.app, id)),
		}
	}
	for _, id := range []string{f.orch.ID, childID} {
		for _, folder := range spellings(id) {
			for _, file := range []string{"README.md", "state.yaml"} {
				for _, tool := range []string{"Edit", "Write"} {
					if rule := tool + "(/" + folder + "/" + file + ")"; !strings.Contains(launch.Command, rule) {
						t.Errorf("launch lacks %s:\n%s", rule, launch.Command)
					}
				}
			}
		}
	}
	for _, folder := range spellings(f.orch.ID) {
		if allow := "Edit(/" + folder + "/**)"; !strings.Contains(launch.Command, allow) {
			t.Errorf("launch lacks %s:\n%s", allow, launch.Command)
		}
	}
}
