package adeflow_test

import (
	"cmp"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/prompts"
	"github.com/kirathecat/kira-studio/internal/shell"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// stage handover. Contract ade-handover: tests/ui/ade-v2-handover.spec.ts reads these.

const hoScenario = "ade-handover"

var hoMask = flowharness.Mask("id", "taskId", "runId", "branchId", "sessionId", "startedAt", "finishedAt", "exitCode",
	"createdAt", "updatedAt", "addedAt", "repliedAt", "sentAt", "attempt")

// assertBoardBeforePrompt: the dialog's draft comes from the board, so its event lands first.
func assertBoardBeforePrompt(t *testing.T, app *flowharness.App, taskID string) {
	t.Helper()
	all := app.Events.Since(0, "")
	for i, ev := range all {
		if ev.Channel != bridge.ChannelPromptsChanged {
			continue
		}
		list, _ := ev.Data.([]prompts.Routed)
		for _, p := range list {
			if p.Kind == prompts.KindHandover && p.Ref == taskID {
				if i == 0 || all[i-1].Channel != adewire.ChannelBoard {
					t.Fatalf("event before the handover prompt = %q, want %q", all[max(i-1, 0)].Channel, adewire.ChannelBoard)
				}
				return
			}
		}
	}
	t.Fatal("no prompts event opened the handover prompt")
}

func handoverPrompts(t *testing.T, app *flowharness.App) []prompts.Routed {
	t.Helper()
	all, err := app.W.PromptsSvc.List()
	if err != nil {
		t.Fatal(err)
	}
	var out []prompts.Routed
	for _, p := range all {
		if p.Kind == prompts.KindHandover {
			out = append(out, p)
		}
	}
	return out
}

func sessionCall(finished bool) fakeagent.MCPCall {
	if finished {
		return stateCall("step.finish", map[string]any{"status": "done"})
	}
	return fakeagent.MCPCall{}
}

// writeTaskFile writes under the task's folder, as an editing agent session would.
func writeTaskFile(t *testing.T, app *flowharness.App, taskID, rel, body string) {
	t.Helper()
	folder, err := app.W.AdeTask.DetailsFolder(ctx, adewire.DiskChangesArgs{TaskID: taskID})
	if err != nil {
		t.Fatal(err)
	}
	path := filepath.Join(folder.Path, rel)
	if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(path, []byte(body), 0o644); err != nil {
		t.Fatal(err)
	}
}

func handovers(t *testing.T, app *flowharness.App, taskID string) []adewire.Handover {
	t.Helper()
	res, err := app.W.AdeTask.Handovers(ctx, adewire.TaskArgs{TaskID: taskID})
	if err != nil {
		t.Fatal(err)
	}
	return res.Handovers
}

func TestStageHandover(t *testing.T) {
	dir := t.TempDir()
	flag := func(n string) string { return filepath.Join(dir, n) }
	app := flowharness.New(t, flowharness.WithTrackerGrace(time.Second))
	// Calls: 1 run `one`, 2 first work session, 3 a session writing after the move.
	claude(app, map[string][]fakeagent.Action{"*": {
		{Name: "done"},
		{WaitBefore: flag("go1"), MCP: []fakeagent.MCPCall{sessionCall(true)}, WaitFile: flag("hold1")},
		{WaitBefore: flag("late"), MCP: []fakeagent.MCPCall{sessionCall(true)}, WaitFile: flag("hold2")},
		{Name: "done"},
	}})
	repo, _ := cloneWithMain(app, filepath.Join(app.Work, "api"))
	rec := importRepo(t, app, repo.Dir)
	saveWorkflow(t, app, "flow", flowYAML("flow", agentStep("one", "")+
		"  - id: work\n    name: Work\n    kind: manual\n    status: in-progress\n    session: true\n"+
		agentStep("two", "")+
		"  - id: ship\n    name: Ship\n    kind: manual\n"))
	task := createTask(t, app, "Fix login", "flow", rec.ID)
	br := branchOf(t, board(t, app), task.ID, rec.ID)
	if _, err := app.W.AdeTask.StartRun(ctx, adewire.StartRunArgs{TaskID: task.ID, BranchNames: map[string]string{br.ID: "feat/api-work"}}); err != nil {
		t.Fatal(err)
	}
	waitRun(t, app, task.ID, "one", "done")
	app.WindowMgr.OpenWindow(shell.WindowRecord{Key: sessionWindow})

	// A finished run leaves its summary for the stage it moved to.
	hs := handovers(t, app, task.ID)
	if len(hs) != 1 || hs[0].Source != "run" || hs[0].FromStepID != "one" || hs[0].ToStepID != "work" || hs[0].Body != "summary-done" {
		t.Fatalf("after run one: %+v, want one handed run row one -> work", hs)
	}
	if in := taskOf(t, board(t, app), task.ID).HandoverIn; in == nil || in.Body != "summary-done" {
		t.Fatalf("board handoverIn = %+v, want the run draft", in)
	}

	// Interactive session writes a draft and says finished: the board offers the stage move.
	first, err := app.W.AdeTask.LaunchStep(ctx, adewire.LaunchStepArgs{TaskID: task.ID})
	if err != nil {
		t.Fatal(err)
	}
	openLaunch(t, app, first)
	waitSession(t, app, first.SessionID, "running")
	writeTaskFile(t, app, task.ID, "handovers/draft-work.md", "Form wired; validation missing.")
	if err := os.WriteFile(flag("go1"), nil, 0o644); err != nil {
		t.Fatal(err)
	}
	var draft adewire.Handover
	testx.WaitUntil(t, waitFor, func() bool {
		ds := taskOf(t, board(t, app), task.ID).HandoverDrafts
		if len(ds) == 1 {
			draft = ds[0]
		}
		return len(ds) == 1 && ds[0].Finished
	})
	if draft.State != "draft" || draft.Source != "agent" || draft.FromStepID != "work" || draft.Body != "Form wired; validation missing." {
		t.Fatalf("draft = %+v", draft)
	}
	if ps := handoverPrompts(t, app); len(ps) != 1 || ps[0].Ref != task.ID {
		t.Fatalf("prompts = %+v, want one handover prompt for the task", ps)
	}
	assertBoardBeforePrompt(t, app, task.ID)
	app.Contract(t, hoScenario, "AdeTaskService.Board#draft", board(t, app), hoMask)

	if err := app.W.AdeTask.DismissHandover(ctx, adewire.TaskArgs{TaskID: task.ID}); err != nil {
		t.Fatal(err)
	}
	if ps := handoverPrompts(t, app); len(ps) != 0 {
		t.Fatalf("prompts after dismiss = %+v", ps)
	}
	if ds := taskOf(t, board(t, app), task.ID).HandoverDrafts; len(ds) != 1 || !ds[0].Dismissed {
		t.Fatalf("drafts after dismiss = %+v, want the draft kept and dismissed", ds)
	}

	if err := app.W.AdeTask.UpdateHandover(ctx, adewire.UpdateHandoverArgs{ID: draft.ID, Body: "Form wired."}); err != nil {
		t.Fatal(err)
	}
	if ds := taskOf(t, board(t, app), task.ID).HandoverDrafts; len(ds) != 1 || ds[0].Body != "Form wired." || !ds[0].Edited {
		t.Fatalf("drafts after edit = %+v", ds)
	}
	if err := app.W.AdeTask.UpdateHandover(ctx, adewire.UpdateHandoverArgs{ID: draft.ID, Body: ""}); err != nil {
		t.Fatal(err)
	}
	if ds := taskOf(t, board(t, app), task.ID).HandoverDrafts; len(ds) != 0 {
		t.Fatalf("drafts after delete = %+v", ds)
	}
	if err := os.WriteFile(flag("hold1"), nil, 0o644); err != nil {
		t.Fatal(err)
	}
	waitSession(t, app, first.SessionID, "stopped")

	// Second session of one stage; the user moves the task with notes mid-run.
	second, err := app.W.AdeTask.LaunchStep(ctx, adewire.LaunchStepArgs{TaskID: task.ID})
	if err != nil {
		t.Fatal(err)
	}
	openLaunch(t, app, second)
	waitSession(t, app, second.SessionID, "running")
	notes := "Validation still missing; start with the error states."
	moved, err := app.W.AdeTask.StepDone(ctx, adewire.StepDoneArgs{TaskID: task.ID, Notes: &notes})
	if err != nil {
		t.Fatal(err)
	}
	app.Contract(t, hoScenario, "AdeTaskService.StepDone", moved, hoMask)
	if moved.EntryStepID != "two" || moved.HandoverIn == nil || moved.HandoverIn.Body != notes ||
		moved.HandoverIn.Source != "user" || moved.HandoverIn.FromStepID != "work" || moved.HandoverIn.ToStepID != "two" {
		t.Fatalf("after StepDone: entry %q, handoverIn %+v", moved.EntryStepID, moved.HandoverIn)
	}
	if len(moved.HandoverDrafts) != 0 {
		t.Fatalf("drafts after the move = %+v, want none", moved.HandoverDrafts)
	}
	hs = handovers(t, app, task.ID)
	app.Contract(t, hoScenario, "AdeTaskService.Handovers", adewire.HandoversResult{Handovers: hs}, hoMask)
	if len(hs) != 2 {
		t.Fatalf("handovers = %+v, want the run row and the stage move", hs)
	}

	// The session of the stage the task left cannot write any more.
	writeTaskFile(t, app, task.ID, "handovers/draft-work.md", "too late")
	if err := os.WriteFile(flag("late"), nil, 0o644); err != nil {
		t.Fatal(err)
	}
	testx.WaitUntil(t, waitFor, func() bool {
		raw, err := os.ReadFile(filepath.Join(app.FakeDir, "mcp-step.finish-2.json"))
		return err == nil && strings.Contains(string(raw), "moved on to")
	})
	if ds := taskOf(t, board(t, app), task.ID).HandoverDrafts; len(ds) != 0 {
		t.Fatalf("stale write created drafts %+v", ds)
	}
	if err := os.WriteFile(flag("hold2"), nil, 0o644); err != nil {
		t.Fatal(err)
	}

	// The next agent stage gets the handover and the task notes in its prompt.
	if _, err := app.W.AdeTask.StartRun(ctx, adewire.StartRunArgs{TaskID: task.ID}); err != nil {
		t.Fatal(err)
	}
	waitRun(t, app, task.ID, "two", "done")
	prompt := fakeFile(t, app, "api-4.prompt")
	if !strings.Contains(prompt, notes) || !strings.Contains(prompt, "Work") {
		t.Fatalf("stage two prompt lacks the handover from Work:\n%s", prompt)
	}

	// Moving a task back with notes records a user row; oversize notes refuse.
	big := strings.Repeat("x", agentmcp.MaxHandoverBytes+1)
	if _, err := app.W.AdeTask.SetTaskStep(ctx, adewire.SetTaskStepArgs{TaskID: task.ID, StepID: "one", Notes: &big}); err == nil {
		t.Fatal("SetTaskStep accepted oversize notes")
	}
	back := "Redo the form from scratch."
	if _, err := app.W.AdeTask.SetTaskStep(ctx, adewire.SetTaskStepArgs{TaskID: task.ID, StepID: "one", Notes: &back}); err != nil {
		t.Fatal(err)
	}
	if in := taskOf(t, board(t, app), task.ID).HandoverIn; in == nil || in.Body != back || in.ToStepID != "one" || in.Source != "user" {
		t.Fatalf("handoverIn after move back = %+v", in)
	}
}

// J-RUN-025: a four-stage chain stores each move's text, edits replace one row's text, and a
// restart keeps it.
func TestHandoverChainFourStagesSurvivesRestart(t *testing.T) {
	app := flowharness.New(t)
	repo, _ := cloneWithMain(app, filepath.Join(app.Work, "api"))
	rec := importRepo(t, app, repo.Dir)
	step := func(id string) string { return "  - id: " + id + "\n    name: " + id + "\n    kind: manual\n" }
	saveWorkflow(t, app, "flow", flowYAML("flow", step("a")+step("b")+step("c")+step("d")))
	task := createTask(t, app, "Chain", "flow", rec.ID)

	texts := []string{"a to b: schema first", "b to c:\n- tests red\n- 日本語 ✓", "c to d: ship it  "}
	for i, text := range texts {
		n := text
		if _, err := app.W.AdeTask.StepDone(ctx, adewire.StepDoneArgs{TaskID: task.ID, Notes: &n}); err != nil {
			t.Fatalf("StepDone %d: %v", i, err)
		}
	}
	chain := func() map[string]adewire.Handover {
		out := map[string]adewire.Handover{}
		for _, h := range handovers(t, app, task.ID) {
			out[h.FromStepID+">"+h.ToStepID] = h
		}
		return out
	}
	want := map[string]string{"a>b": texts[0], "b>c": texts[1], "c>d": texts[2]}
	check := func(label string) {
		t.Helper()
		got := chain()
		if len(got) != len(want) {
			t.Fatalf("%s: chain = %d rows, want %d", label, len(got), len(want))
		}
		for k, body := range want {
			if got[k].Body != body || got[k].State != "handed" {
				t.Fatalf("%s: row %s = %q (%s), want %q handed", label, k, got[k].Body, got[k].State, body)
			}
		}
	}
	check("after the moves")

	if err := app.W.AdeTask.UpdateHandover(ctx, adewire.UpdateHandoverArgs{ID: chain()["b>c"].ID, Body: "b to c: edited"}); err != nil {
		t.Fatal(err)
	}
	want["b>c"] = "b to c: edited"
	check("after the edit")
	app.Restart()
	check("after restart")
}

// Two each-repo runs of one step each leave their own draft. Contract ade-handover-each-repo:
// tests/ui/ade-v2-handover.spec.ts reads these.

const hoEachScenario = "ade-handover-each-repo"

const (
	apiDraft = "API: endpoint added."
	webDraft = "WEB: form wired."
)

type hoEach struct {
	app          *flowharness.App
	task         adewire.Task
	apiBr, webBr string
}

// newHoEach runs step `one` on api and web (then manual review). Both drafts reach the disk before
// either run finishes: web writes once api did, api finishes once web wrote. api also writes a
// draft for a branch no run has. webEnd is web's finish status.
func newHoEach(t *testing.T, webEnd string) *hoEach {
	t.Helper()
	flag := holdDir(t)
	app := flowharness.New(t)
	claude(app, map[string][]fakeagent.Action{
		"api": {{
			Draft: apiDraft, TaskFiles: map[string]string{"handovers/draft-one.nope.md": "stray"},
			Sh: "touch " + flag("api-wrote"), WaitFile: flag("web-wrote"), Name: "done",
		}},
		"web": {{WaitBefore: flag("api-wrote"), Draft: webDraft, Sh: "touch " + flag("web-wrote"), Name: webEnd}},
	})
	repoAPI, _ := cloneWithMain(app, filepath.Join(app.Work, "api"))
	repoWeb, _ := cloneWithMain(app, filepath.Join(app.Work, "web"))
	api, web := importRepo(t, app, repoAPI.Dir), importRepo(t, app, repoWeb.Dir)
	saveWorkflow(t, app, "flow", flowYAML("flow", agentStep("one", "")+
		"  - id: review\n    name: Review\n    kind: manual\n"))
	task := createTask(t, app, "Fix login", "flow", api.ID, web.ID)
	b := board(t, app)
	f := &hoEach{app: app, task: task, apiBr: branchOf(t, b, task.ID, api.ID).ID, webBr: branchOf(t, b, task.ID, web.ID).ID}
	names := map[string]string{f.apiBr: "feat/api-one", f.webBr: "feat/web-one"}
	if _, err := app.W.AdeTask.StartRun(ctx, adewire.StartRunArgs{TaskID: task.ID, BranchNames: names}); err != nil {
		t.Fatal(err)
	}
	return f
}

// runsOne waits until both runs of step one settled and returns them by branch.
func (f *hoEach) runsOne(t *testing.T) map[string]adewire.Run {
	t.Helper()
	var out map[string]adewire.Run
	testx.WaitUntil(t, waitFor, func() bool {
		out = map[string]adewire.Run{}
		for _, r := range taskOf(t, board(t, f.app), f.task.ID).Runs {
			if r.StepID != "one" {
				continue
			}
			if r.State == "pending" || r.State == "running" {
				return false
			}
			out[r.BranchID] = r
		}
		return len(out) == 2
	})
	return out
}

func (f *hoEach) noApprovals(t *testing.T) {
	t.Helper()
	if !dfNoItem(t, f.app, f.task.ID) {
		items, _ := f.app.W.ApprovalsSvc.List()
		t.Fatalf("approvals = %+v, want none: each run writes its own draft", items)
	}
}

func (f *hoEach) folderFiles(t *testing.T, glob string) []string {
	t.Helper()
	folder, err := f.app.W.AdeTask.DetailsFolder(ctx, adewire.DiskChangesArgs{TaskID: f.task.ID})
	if err != nil {
		t.Fatal(err)
	}
	files, err := filepath.Glob(filepath.Join(folder.Path, glob))
	if err != nil {
		t.Fatal(err)
	}
	for i := range files {
		files[i], _ = filepath.Rel(folder.Path, files[i])
	}
	return files
}

const joined = "## api · feat/api-one\n\n" + apiDraft + "\n\n## web · feat/web-one\n\n" + webDraft

// TestHandoverEachRepo: web ends needs_input, so both drafts stay open for the user's move.
func TestHandoverEachRepo(t *testing.T) {
	f := newHoEach(t, "needs_input")
	runs := f.runsOne(t)
	if r := runs[f.apiBr]; r.State != "done" || r.Summary != apiDraft {
		t.Fatalf("api run = %s %q, want done %q (outcome %+v)", r.State, r.Summary, apiDraft, r.Outcome)
	}
	if r := runs[f.webBr]; r.State != "stuck" || r.Summary != webDraft {
		t.Fatalf("web run = %s %q, want stuck %q", r.State, r.Summary, webDraft)
	}
	f.noApprovals(t)

	drafts := taskOf(t, board(t, f.app), f.task.ID).HandoverDrafts
	labels := map[string]string{}
	for _, d := range drafts {
		labels[d.TargetLabel] = d.Body
	}
	if len(drafts) != 2 || labels["api · feat/api-one"] != apiDraft || labels["web · feat/web-one"] != webDraft {
		t.Fatalf("board drafts = %+v, want one per branch", drafts)
	}
	// Drafts arrive in write order, which races; the contract stores them by label.
	sorted := board(t, f.app)
	for i := range sorted.Tasks {
		slices.SortFunc(sorted.Tasks[i].HandoverDrafts, func(a, b adewire.Handover) int {
			return strings.Compare(a.TargetLabel, b.TargetLabel)
		})
	}
	f.app.Contract(t, hoEachScenario, "AdeTaskService.Board#drafts", sorted, hoMask)

	// An agent step has no Done button: the user moves to review; nil notes hand the drafts on.
	moved, err := f.app.W.AdeTask.SetTaskStep(ctx, adewire.SetTaskStepArgs{TaskID: f.task.ID, StepID: "review"})
	if err != nil {
		t.Fatal(err)
	}
	f.app.Contract(t, hoEachScenario, "AdeTaskService.SetTaskStep", moved, hoMask)
	hs := handovers(t, f.app, f.task.ID)
	f.app.Contract(t, hoEachScenario, "AdeTaskService.Handovers", adewire.HandoversResult{Handovers: hs}, hoMask)
	if len(hs) != 1 || hs[0].State != model.AdeHandoverHanded || hs[0].FromStepID != "one" || hs[0].ToStepID != "review" || hs[0].Body != joined {
		t.Fatalf("handovers = %+v, want one handed row one -> review with %q", hs, joined)
	}
	if len(moved.HandoverDrafts) != 0 {
		t.Fatalf("drafts after the move = %+v, want none", moved.HandoverDrafts)
	}
	testx.WaitUntil(t, waitFor, func() bool {
		return len(f.folderFiles(t, "handovers/draft-one*")) == 0
	})
	if files := f.folderFiles(t, "handovers/*.md"); len(files) != 1 {
		t.Fatalf("handovers/ = %v, want the one handed file", files)
	}
}

// TestHandoverEachRepoRunsDone: both runs finish, so the run row joins both drafts.
func TestHandoverEachRepoRunsDone(t *testing.T) {
	f := newHoEach(t, "done")
	runs := f.runsOne(t)
	if r := runs[f.apiBr]; r.State != "done" || r.Summary != apiDraft {
		t.Fatalf("api run = %s %q, want done %q (outcome %+v)", r.State, r.Summary, apiDraft, r.Outcome)
	}
	if r := runs[f.webBr]; r.State != "done" || r.Summary != webDraft {
		t.Fatalf("web run = %s %q, want done %q", r.State, r.Summary, webDraft)
	}
	f.noApprovals(t)
	var hs []adewire.Handover
	testx.WaitUntil(t, waitFor, func() bool {
		hs = handovers(t, f.app, f.task.ID)
		return len(hs) == 1
	})
	if hs[0].Source != "run" || hs[0].FromStepID != "one" || hs[0].ToStepID != "review" || hs[0].Body != joined {
		t.Fatalf("handovers = %+v, want one run row one -> review with %q", hs, joined)
	}
	if ds := taskOf(t, board(t, f.app), f.task.ID).HandoverDrafts; len(ds) != 0 {
		t.Fatalf("drafts after the run row = %+v, want none", ds)
	}
	testx.WaitUntil(t, waitFor, func() bool {
		return len(f.folderFiles(t, "handovers/draft-one*")) == 0
	})
}

// TestHandoverEachRepoStrayTarget: a draft for a branch no run has is refused and removed, never a
// third draft.
func TestHandoverEachRepoStrayTarget(t *testing.T) {
	f := newHoEach(t, "needs_input")
	f.runsOne(t)
	testx.WaitUntil(t, waitFor, func() bool {
		return len(f.folderFiles(t, "handovers/draft-one.nope.md")) == 0
	})
	if ds := taskOf(t, board(t, f.app), f.task.ID).HandoverDrafts; len(ds) != 2 {
		t.Fatalf("board drafts = %+v, want the two branch drafts only", ds)
	}
}

// TestHandoverEachRepoTargetsDropBeforeMove: removing api leaves the step one target before the
// move. The joined text still heads web's draft with its repo label, never its branch id, and
// the move with the board's own prefill stores the row unedited. The removed api branch keeps no
// label on either side, so both join it by id.
func TestHandoverEachRepoTargetsDropBeforeMove(t *testing.T) {
	f := newHoEach(t, "needs_input")
	f.runsOne(t)
	if err := f.app.W.AdeTask.RemoveTaskRepo(ctx, adewire.RemoveTaskRowArgs{BranchID: f.apiBr}); err != nil {
		t.Fatal(err)
	}
	// Dialog prefill: joinDrafts.ts over the board's drafts, label else branch id, sorted by it.
	type part struct{ name, text string }
	var parts []part
	for _, d := range taskOf(t, board(t, f.app), f.task.ID).HandoverDrafts {
		n := cmp.Or(d.TargetLabel, d.TargetBranchID)
		parts = append(parts, part{n, "## " + n + "\n\n" + d.Body})
	}
	slices.SortFunc(parts, func(a, b part) int { return strings.Compare(a.name, b.name) })
	var texts []string
	for _, p := range parts {
		texts = append(texts, p.text)
	}
	prefill := strings.Join(texts, "\n\n")
	if len(parts) != 2 || !strings.Contains(prefill, "## web · feat/web-one\n\n"+webDraft) || strings.Contains(prefill, "## "+f.webBr) {
		t.Fatalf("prefill = %q, want web headed by its repo label", prefill)
	}
	if _, err := f.app.W.AdeTask.SetTaskStep(ctx, adewire.SetTaskStepArgs{TaskID: f.task.ID, StepID: "review", Notes: &prefill}); err != nil {
		t.Fatal(err)
	}
	hs := handovers(t, f.app, f.task.ID)
	if len(hs) != 1 || hs[0].State != model.AdeHandoverHanded || hs[0].Body != prefill || hs[0].Edited {
		t.Fatalf("handovers = %+v, want one handed unedited row with body %q", hs, prefill)
	}
}
