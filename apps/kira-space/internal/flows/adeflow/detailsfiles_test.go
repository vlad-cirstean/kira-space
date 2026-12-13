package adeflow_test

import (
	"encoding/json"
	"io/fs"
	"os"
	"path/filepath"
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

// TestDetailsFirstTry: the paths an agent takes on a first try work, and each error names the fix.
func TestDetailsFirstTry(t *testing.T) {
	app := flowharness.New(t)
	repo, _ := cloneWithMain(app, filepath.Join(app.Work, "api"))
	rec := importRepo(t, app, repo.Dir)
	task := createTask(t, app, "Login form", rec.ID)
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
