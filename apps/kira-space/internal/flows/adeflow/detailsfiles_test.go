package adeflow_test

import (
	"encoding/json"
	"io/fs"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/approvals"
)

// task files, edit approvals by author. Contract ade-details-files:
// tests/ui/ade-v2-details-files.spec.ts reads these and runs the same scenario through the UI.

const dfScenario = "ade-details-files"

var dfMask = flowharness.Mask("id", "taskId", "createdAt", "updatedAt", "sessionId", "expiresAt", "linkedAt", "addedAt")

func dfFolder(t *testing.T, app *flowharness.App, taskID string) string {
	t.Helper()
	res, err := app.W.AdeTask.DetailsFolder(ctx, adewire.DiskChangesArgs{TaskID: taskID})
	if err != nil {
		t.Fatal(err)
	}
	return res.Path
}

func dfRead(t *testing.T, folder, rel string) string {
	t.Helper()
	raw, err := os.ReadFile(filepath.Join(folder, rel))
	if err != nil {
		t.Fatal(err)
	}
	return string(raw)
}

func dfWrite(t *testing.T, folder, rel, body string) {
	t.Helper()
	path := filepath.Join(folder, rel)
	if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(path, []byte(body), 0o644); err != nil {
		t.Fatal(err)
	}
}

func dfNotes(t *testing.T, folder string) []string {
	t.Helper()
	files, err := filepath.Glob(filepath.Join(folder, "notes", "*.md"))
	if err != nil {
		t.Fatal(err)
	}
	for i := range files {
		files[i], _ = filepath.Rel(folder, files[i])
	}
	return files
}

func dfDetailsItem(t *testing.T, app *flowharness.App, taskID string) approvals.Item {
	t.Helper()
	all, err := app.W.ApprovalsSvc.List()
	if err != nil {
		t.Fatal(err)
	}
	for _, it := range all {
		if it.ID == approvals.KindDetailsEdit+":"+taskID {
			return it
		}
	}
	t.Fatalf("no details.edit approval for task %s in %+v", taskID, all)
	return approvals.Item{}
}

func dfNoItem(t *testing.T, app *flowharness.App, taskID string) bool {
	t.Helper()
	all, err := app.W.ApprovalsSvc.List()
	if err != nil {
		t.Fatal(err)
	}
	for _, it := range all {
		if it.ID == approvals.KindDetailsEdit+":"+taskID {
			return false
		}
	}
	return true
}

func dfAnswer(t *testing.T, app *flowharness.App, taskID string, approve bool, approved ...string) {
	t.Helper()
	id := approvals.KindDetailsEdit + ":" + taskID
	args := approvals.AnswerArgs{IDs: []string{id}, Approve: approve}
	if approve {
		raw, err := json.Marshal(map[string]any{"approved": approved})
		if err != nil {
			t.Fatal(err)
		}
		args.Options = map[string]json.RawMessage{id: raw}
	}
	res, err := app.W.ApprovalsSvc.Answer(args)
	if err != nil || res[0].Error != "" {
		t.Fatalf("answer = %+v, %v", res, err)
	}
}

func dfNote(t *testing.T, app *flowharness.App, taskID string) string {
	t.Helper()
	var body string
	found := false
	for _, h := range handovers(t, app, taskID) {
		if h.State == "note" { // newest first: the last is the oldest, the user's first note
			body, found = h.Body, true
		}
	}
	if !found {
		t.Fatal("no note in the chain")
	}
	return body
}

func dfHandoverBodies(t *testing.T, app *flowharness.App, taskID string) []string {
	t.Helper()
	var out []string
	for _, h := range handovers(t, app, taskID) {
		out = append(out, h.State+": "+h.Body)
	}
	return out
}

// dfSync is the watcher's pass as session-1: named files, or every task file.
func dfSync(t *testing.T, app *flowharness.App, taskID string, rels ...string) string {
	t.Helper()
	return dfSyncAs(t, app, taskID, "session-1", rels...)
}

// dfSyncAs is dfSync as the named agent session.
func dfSyncAs(t *testing.T, app *flowharness.App, taskID, session string, rels ...string) string {
	t.Helper()
	if len(rels) == 0 {
		folder := dfFolder(t, app, taskID)
		_ = filepath.WalkDir(folder, func(p string, d fs.DirEntry, err error) error {
			rel, rerr := filepath.Rel(folder, p)
			if err != nil || rerr != nil || d.IsDir() || strings.HasPrefix(rel, ".") || strings.Contains(rel, "/.") {
				return nil
			}
			switch rel {
			case "README.md", "task.yaml", "state.yaml":
			default:
				rels = append(rels, filepath.ToSlash(rel))
			}
			return nil
		})
	}
	reply, err := app.W.AdeBoard.SyncTaskFiles(ctx, agentmcp.SpaceCall{TaskID: taskID, SessionID: session}, rels)
	if err != nil {
		t.Fatal(err)
	}
	return reply
}

func dfDisk(t *testing.T, app *flowharness.App, taskID string) []adewire.DiskChange {
	t.Helper()
	res, err := app.W.AdeTask.DetailsDiskChanges(ctx, adewire.DiskChangesArgs{TaskID: taskID})
	if err != nil {
		t.Fatal(err)
	}
	return res
}

func TestDetailsFiles(t *testing.T) {
	app := flowharness.New(t)
	repo, _ := cloneWithMain(app, filepath.Join(app.Work, "api"))
	rec := importRepo(t, app, repo.Dir)
	saveWorkflow(t, app, "flow", flowYAML("flow", "  - id: work\n    name: Work\n    kind: manual\n    session: true\n"))
	task := createTask(t, app, "Login form", "flow", rec.ID)
	folder := dfFolder(t, app, task.ID)

	const first = "Check the error states."
	addNote := adewire.AddNoteArgs{TaskID: task.ID, Body: first}
	app.Contract(t, dfScenario, "args:AdeTaskService.AddNote", addNote, dfMask)
	note, err := app.W.AdeTask.AddNote(ctx, addNote)
	if err != nil {
		t.Fatal(err)
	}
	app.Contract(t, dfScenario, "AdeTaskService.AddNote", note, dfMask)
	files := dfNotes(t, folder)
	if len(files) != 1 || dfRead(t, folder, files[0]) != first {
		t.Fatalf("note files = %v, want one holding %q", files, first)
	}
	noteRel := files[0]
	if !strings.HasPrefix(dfRead(t, folder, "README.md"), "<!--") && !strings.Contains(dfRead(t, folder, "README.md"), "Login form") {
		t.Fatalf("README = %q, want the task title", dfRead(t, folder, "README.md"))
	}
	if d := dfDisk(t, app, task.ID); len(d) != 0 {
		t.Fatalf("disk changes after the app's own write = %+v, want none", d)
	}

	// 2. An agent adds a link in the links file: accepted, no approval.
	dfWrite(t, folder, "links.yaml", "links:\n  - {kind: doc, title: Design notes, ref: docs/design.md}\n")
	reply := dfSync(t, app, task.ID)
	if !strings.HasPrefix(reply, "accepted 1, pending user 0, invalid 0\n") {
		t.Fatalf("link submit reply = %q", reply)
	}
	arts := artifactsOf(t, app, task.ID)
	if a, ok := findArtifact(arts, "doc", "Design notes"); !ok || a.Source != "agent" || a.Ref != "docs/design.md" {
		t.Fatalf("artifacts = %+v, want the agent's doc", arts.Artifacts)
	}
	app.Contract(t, dfScenario, "AdeTaskService.Artifacts#link", arts, dfMask)

	// 3. The agent writes the handover and says done: a draft row.
	dfWrite(t, folder, "handovers/draft-work.md", "Form wired; validation missing.")
	reply = dfSync(t, app, task.ID)
	if !strings.HasPrefix(reply, "accepted 1, pending user 0, invalid 0") {
		t.Fatalf("draft submit reply = %q", reply)
	}
	if note, err := app.W.AdeBoard.FinishSession(ctx, agentmcp.SpaceCall{TaskID: task.ID, SessionID: "session-1"}); err != nil || !strings.Contains(note, "The user was asked to move the task on") {
		t.Fatalf("session step.finish = %q, %v", note, err)
	}
	if got := dfHandoverBodies(t, app, task.ID); len(got) != 2 || got[0] != "draft: Form wired; validation missing." {
		t.Fatalf("chain = %q, want the draft, then the note", got)
	}
	if d := taskOf(t, board(t, app), task.ID).HandoverDrafts; len(d) != 1 || !d[0].Finished || d[0].Source != "agent" {
		t.Fatalf("drafts = %+v, want one finished agent draft", d)
	}
	app.Contract(t, dfScenario, "AdeTaskService.Handovers#draft", adewire.HandoversResult{Handovers: handovers(t, app, task.ID)}, dfMask)

	// 4. A user's note is the user's: an agent edit applies at once.
	if _, err := app.W.AdeTask.AddNote(ctx, adewire.AddNoteArgs{TaskID: task.ID, Body: "Newer note."}); err != nil {
		t.Fatal(err)
	}
	const changed = "Check the error states and the empty form."
	dfWrite(t, folder, noteRel, changed)
	reply = dfSync(t, app, task.ID, noteRel)
	if !strings.HasPrefix(reply, "accepted 1, pending user 0, invalid 0\n") {
		t.Fatalf("user note edit reply = %q, want it applied", reply)
	}
	if got := dfNote(t, app, task.ID); got != changed {
		t.Fatalf("note after the agent's edit = %q, want the agent's text", got)
	}
	if !dfNoItem(t, app, task.ID) {
		t.Fatal("an approval is open for an edit of the user's note")
	}

	// 5. Another agent's note: a newer note makes it older; editing it waits for the user, with
	// cause and diff.
	const agentRel, agentBody = "notes/20261101T100000-s2.md", "Agent note."
	dfWrite(t, folder, agentRel, agentBody)
	if reply = dfSyncAs(t, app, task.ID, "session-2", agentRel); !strings.HasPrefix(reply, "accepted 1, pending user 0, invalid 0") {
		t.Fatalf("session-2 note reply = %q", reply)
	}
	if _, err := app.W.AdeTask.AddNote(ctx, adewire.AddNoteArgs{TaskID: task.ID, Body: "Last note."}); err != nil {
		t.Fatal(err)
	}
	const agentEdit = "Agent note, edited."
	dfWrite(t, folder, agentRel, agentEdit)
	reply = dfSyncAs(t, app, task.ID, "session-3", agentRel)
	if !strings.HasPrefix(reply, "accepted 0, pending user 1, invalid 0\n") || !strings.Contains(reply, "another agent's note") {
		t.Fatalf("other agent's note edit reply = %q", reply)
	}
	item := dfDetailsItem(t, app, task.ID)
	app.Contract(t, dfScenario, "ApprovalsService.List#detailsEdit", []approvals.Item{item}, dfMask)
	if !slices.Contains(dfHandoverBodies(t, app, task.ID), "note: "+agentBody) {
		t.Fatalf("chain before the answer = %q, want the held text", dfHandoverBodies(t, app, task.ID))
	}
	app.Contract(t, dfScenario, "args:ApprovalsService.Answer#approve", map[string]any{"approved": []string{agentRel}})
	dfAnswer(t, app, task.ID, true, agentRel)
	if !slices.Contains(dfHandoverBodies(t, app, task.ID), "note: "+agentEdit) {
		t.Fatalf("chain after approve = %q, want the agent's text", dfHandoverBodies(t, app, task.ID))
	}
	if got := dfRead(t, folder, agentRel); got != agentEdit {
		t.Fatalf("note file after approve = %q", got)
	}

	// 6. A denied edit restores the file.
	dfWrite(t, folder, agentRel, "Drop the second check.")
	dfSyncAs(t, app, task.ID, "session-3", agentRel)
	dfAnswer(t, app, task.ID, false)
	if got := dfRead(t, folder, agentRel); got != agentEdit {
		t.Fatalf("note file after deny = %q, want it restored to %q", got, agentEdit)
	}
	if !slices.Contains(dfHandoverBodies(t, app, task.ID), "note: "+agentEdit) {
		t.Fatalf("chain after deny = %q", dfHandoverBodies(t, app, task.ID))
	}

	// 7. A hand edit outside any pass is a disk change; Accept keeps it, Discard restores.
	dfWrite(t, folder, noteRel, "Edited by hand.")
	changes := dfDisk(t, app, task.ID)
	if len(changes) != 1 || changes[0].Path != noteRel || changes[0].State != "edited" || changes[0].Pending || changes[0].Diff == "" {
		t.Fatalf("disk changes = %+v, want the hand-edited note", changes)
	}
	app.Contract(t, dfScenario, "AdeTaskService.DetailsDiskChanges", changes, dfMask)
	accept := adewire.DiskResolveArgs{TaskID: task.ID, Paths: []string{noteRel}}
	app.Contract(t, dfScenario, "args:AdeTaskService.DetailsAcceptDisk", accept, dfMask)
	if err := app.W.AdeTask.DetailsAcceptDisk(ctx, accept); err != nil {
		t.Fatal(err)
	}
	if got := dfNote(t, app, task.ID); got != "Edited by hand." {
		t.Fatalf("note after accept = %q", got)
	}
	if d := dfDisk(t, app, task.ID); len(d) != 0 {
		t.Fatalf("disk changes after accept = %+v", d)
	}
	dfWrite(t, folder, noteRel, "Typo.")
	discard := adewire.DiskResolveArgs{TaskID: task.ID, Paths: []string{noteRel}} // the dialog sends the paths it lists
	app.Contract(t, dfScenario, "args:AdeTaskService.DetailsDiscardDisk", discard, dfMask)
	if err := app.W.AdeTask.DetailsDiscardDisk(ctx, discard); err != nil {
		t.Fatal(err)
	}
	if got := dfRead(t, folder, noteRel); got != "Edited by hand." {
		t.Fatalf("note file after discard = %q, want it restored", got)
	}
	// 8. Discard all (no paths) leaves a file whose edit awaits approval.
	dfWrite(t, folder, agentRel, "Held edit.")
	dfSyncAs(t, app, task.ID, "session-3", agentRel)
	dfWrite(t, folder, noteRel, "Typo again.")
	if err := app.W.AdeTask.DetailsDiscardDisk(ctx, adewire.DiskResolveArgs{TaskID: task.ID}); err != nil {
		t.Fatal(err)
	}
	if got := dfRead(t, folder, noteRel); got != "Edited by hand." {
		t.Fatalf("note file after discard all = %q, want it restored", got)
	}
	if got := dfRead(t, folder, agentRel); got != "Held edit." {
		t.Fatalf("held file after discard all = %q, want the pending edit kept", got)
	}
	dfDetailsItem(t, app, task.ID)
	dfAnswer(t, app, task.ID, false)

	app.Contract(t, dfScenario, "AdeTaskService.Handovers#final", adewire.HandoversResult{Handovers: handovers(t, app, task.ID)}, dfMask)
}

// TestDetailsFirstTry: the paths an agent takes on a first try work, and each error names the fix.
func TestDetailsFirstTry(t *testing.T) {
	app := flowharness.New(t)
	repo, _ := cloneWithMain(app, filepath.Join(app.Work, "api"))
	rec := importRepo(t, app, repo.Dir)
	saveWorkflow(t, app, "flow", flowYAML("flow", "  - id: work\n    name: Work\n    kind: manual\n    session: true\n"))
	task := createTask(t, app, "Login form", "flow", rec.ID)
	folder := dfFolder(t, app, task.ID)

	links := dfRead(t, folder, "links.yaml")
	if !strings.Contains(links, "Entry: - {kind: changeRequest|issue|deployment|doc|link") || !strings.HasSuffix(links, "links: []\n") {
		t.Fatalf("fresh links.yaml = %q, want the entry shape and an empty list", links)
	}

	dfWrite(t, folder, "links.yaml", "links:\n  - https://x.test/pr/1\n  - {url: https://x.test/i/2}\n")
	if reply := dfSync(t, app, task.ID); !strings.Contains(reply, "invalid 0") {
		t.Fatalf("lenient links reply = %q", reply)
	}
	arts := artifactsOf(t, app, task.ID)
	for _, title := range []string{"x.test/pr/1", "x.test/i/2"} {
		if a, ok := findArtifact(arts, "link", title); !ok || a.Source != "agent" {
			t.Fatalf("artifacts = %+v, want an agent link titled %q", arts.Artifacts, title)
		}
	}

	dfWrite(t, folder, "links.yaml", "links:\n  - {kind: pr, url: https://x.test/p}\n")
	if reply := dfSync(t, app, task.ID); !strings.Contains(reply, "use changeRequest, issue, deployment, doc or link") {
		t.Fatalf("bad kind reply = %q, want the kinds", reply)
	}

	dfWrite(t, folder, "links.yaml", "prs:\n  - https://x.test/p\n")
	if reply := dfSync(t, app, task.ID); !strings.Contains(reply, `unknown key "prs"; top keys are jira, pr, links; a link has kind, title, url, ref.`) {
		t.Fatalf("unknown key reply = %q, want the valid keys", reply)
	}

	for rel, want := range map[string]string{
		"state.yaml": "Change task state with the state tool",
		"task.yaml":  "Put your text in notes/<name>.md or your handover draft.",
		"README.md":  "README.md is Kira's; Kira restored it.",
	} {
		dfWrite(t, folder, rel, "edited: true\n")
		if reply := dfSync(t, app, task.ID, rel); !strings.Contains(reply, want) {
			t.Fatalf("%s edit reply = %q, want %q", rel, reply, want)
		}
	}
}
