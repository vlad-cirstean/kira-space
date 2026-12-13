package adeflow_test

import (
	"os"
	"path/filepath"
	"strconv"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/fakehost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/githost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/repocfg"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/shell"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// task artifacts. Contract ade-artifacts: tests/ui/ade-v2-artifacts.spec.ts reads these.

const (
	artBranch  = "feat/api-work"
	artPRURL   = "https://forge.test/acme/api/-/merge_requests/7"
	artIssue   = "https://forge.test/acme/api/-/issues/3"
	artPreview = "https://preview.example/1"
)

var artMask = flowharness.Mask("id", "createdAt", "ref", "secondary", "taskId", "sessionId")

// artSlots keeps the Jira and PR slots so a rewrite does not clear them.
const artSlots = "jira: {key: KIRA-12, url: \"https://jira.test/browse/KIRA-12\"}\npr: " + artIssue + "\n"

func linksYAML(slots string, items ...map[string]any) string {
	var sb strings.Builder
	sb.WriteString(slots)
	sb.WriteString("links:\n")
	for _, it := range items {
		var parts []string
		for _, k := range []string{"kind", "title", "url", "ref"} {
			if v, _ := it[k].(string); v != "" {
				parts = append(parts, k+": "+strconv.Quote(v))
			}
		}
		sb.WriteString("  - {" + strings.Join(parts, ", ") + "}\n")
	}
	return sb.String()
}

func artItem(kind, title, url, ref string) map[string]any {
	return map[string]any{"kind": kind, "title": title, "url": url, "ref": ref}
}

func artifactsOf(t *testing.T, app *flowharness.App, taskID string) adewire.ArtifactsResult {
	t.Helper()
	res, err := app.W.AdeTask.Artifacts(ctx, adewire.TaskArgs{TaskID: taskID})
	if err != nil {
		t.Fatalf("Artifacts: %v", err)
	}
	return res
}

func findArtifact(res adewire.ArtifactsResult, kind, title string) (adewire.Artifact, bool) {
	for _, a := range res.Artifacts {
		if a.Kind == kind && a.Title == title {
			return a, true
		}
	}
	return adewire.Artifact{}, false
}

func TestTaskArtifacts(t *testing.T) {
	dir := t.TempDir()
	hold1, hold2 := filepath.Join(dir, "hold1"), filepath.Join(dir, "hold2")
	design := artItem("doc", "Design notes", "", "docs/design.md")
	thePR := artItem("link", "The PR", artPRURL, "")
	forge := fakehost.New()
	forge.AddChangeRequest(githost.ChangeRequest{
		Number: 7, Title: "Fix login", State: "open", HeadRef: artBranch, HeadOwner: "acme", BaseRef: "main", URL: artPRURL,
	})
	app := flowharness.New(t, flowharness.WithGitHost(anyRemoteForge{forge}), flowharness.WithoutGh(), flowharness.WithTrackerGrace(time.Second))
	claude(app, map[string][]fakeagent.Action{"*": {{WaitFile: hold1}, {WaitFile: hold2}}})
	t.Cleanup(func() { _ = os.WriteFile(hold1, nil, 0o644); _ = os.WriteFile(hold2, nil, 0o644) })
	repo, _ := cloneWithMain(app, filepath.Join(app.Work, "api"))
	rec := importRepo(t, app, repo.Dir)
	task := createTask(t, app, "Fix login", rec.ID)
	app.WindowMgr.OpenWindow(shell.WindowRecord{Key: sessionWindow})

	hostURL := artIssue
	if _, err := app.W.AdeTask.UpdateTask(ctx, adewire.UpdateTaskArgs{TaskID: task.ID, Patch: adewire.TaskPatch{
		HostURL: &hostURL, Jira: &adewire.Jira{Key: "KIRA-12", URL: "https://jira.test/browse/KIRA-12"},
	}}); err != nil {
		t.Fatal(err)
	}
	first := app.LaunchAgentOn(t, task.ID, rec.ID, artBranch)
	br := branchOf(t, board(t, app), task.ID, rec.ID)
	commitIn(t, br.Worktree, "implement.txt")
	gitOut(t, br.Worktree, "push", "-q", "origin", artBranch)
	app.OpenLaunch(t, first)
	waitSession(t, app, first.SessionID, "running")
	testx.WaitUntil(t, waitFor, func() bool {
		return branchOf(t, board(t, app), task.ID, rec.ID).Ahead == 1
	})
	gitOut(t, repo.Dir, "merge", "-q", "--ff-only", artBranch)
	setRepoFile(t, app, rec.ID, func(rf *repocfg.File) {
		rf.Environments = []repocfg.Environment{{Name: "prod", DeployedSHAScript: "git rev-parse HEAD"}}
	})
	testx.WaitUntil(t, waitFor, func() bool {
		b := branchOf(t, board(t, app), task.ID, rec.ID)
		return len(b.Deployments) == 1 && b.Deployments[0].Status == "deployed"
	})
	testx.WaitUntil(t, waitFor, func() bool {
		_, ok := findArtifact(artifactsOf(t, app, task.ID), "changeRequest", "Fix login")
		return ok
	})

	// The agent reports links by saving the links file; a second save renames the preview.
	folder := dfFolder(t, app, task.ID)
	dfWrite(t, folder, "links.yaml", linksYAML(artSlots, design, artItem("deployment", "Preview", artPreview, ""), thePR))
	if text := dfSync(t, app, task.ID, "links.yaml"); !strings.HasPrefix(text, "accepted 1, pending user 0, invalid 0") {
		t.Fatalf("links sync = %q", text)
	}
	dfWrite(t, folder, "links.yaml", linksYAML(artSlots, design, artItem("deployment", "Preview env", artPreview, ""), thePR))
	if text := dfSync(t, app, task.ID, "links.yaml"); !strings.HasPrefix(text, "accepted 1, pending user 0, invalid 0") {
		t.Fatalf("rename sync = %q", text)
	}

	// 1) Detected rows once each; the reported PR folds into the detected one.
	res := artifactsOf(t, app, task.ID)
	pr, ok := findArtifact(res, "changeRequest", "Fix login")
	if !ok || pr.Source != "host" || pr.Status != "open" || pr.URL != artPRURL || pr.Ref != "#7" || pr.ID != "" {
		t.Fatalf("change request = %+v, want the detected PR #7 once", pr)
	}
	if pr.Category != "changeRequest" || pr.Face.Primary != "Fix login" || pr.Face.Mono || pr.Face.Secondary != "#7" {
		t.Fatalf("change request face = %q %+v, want the titled row with #7 beside it", pr.Category, pr.Face)
	}
	if a, ok := findArtifact(res, "branch", artBranch); !ok || a.Source != "git" || a.Ref == "" || a.Status != "pushed" {
		t.Fatalf("branch = %+v", a)
	} else if a.Category != "branch" || a.Face.Primary != artBranch || !a.Face.Mono || a.Face.Host == "" {
		t.Fatalf("branch face = %q %+v, want the branch name in data font over its host", a.Category, a.Face)
	}
	if a, ok := findArtifact(res, "deployment", "prod"); !ok || a.Source != "git" || a.Status != "deployed" || len(a.Ref) != 7 {
		t.Fatalf("deployment = %+v", a)
	} else if a.Category != "deployment" || a.Face.Primary != "prod" || a.Face.Mono || a.Face.Secondary != a.Ref || a.Face.HostKind != "repo" || a.Face.Host == "" {
		t.Fatalf("deployment face = %q %+v, want env over repo, sha beside it", a.Category, a.Face)
	}
	if a, ok := findArtifact(res, "issue", "KIRA-12"); ok {
		t.Fatalf("jira row = %+v, want none: the Jira slot is no artifact", a)
	}
	if a, ok := findArtifact(res, "issue", "api#3"); !ok || a.Source != "task" || a.URL != artIssue {
		t.Fatalf("host link = %+v", a)
	}
	doc, ok := findArtifact(res, "doc", "Design notes")
	if !ok || doc.Source != "agent" || doc.Ref != "docs/design.md" || doc.ID == "" {
		t.Fatalf("doc = %+v", doc)
	}
	app.Contract(t, "ade-artifacts", "AdeTaskService.Artifacts", res, artMask)

	preview := 0
	for _, a := range res.Artifacts {
		if a.URL == artPreview {
			preview++
			if a.Title != "Preview env" || a.Source != "agent" {
				t.Fatalf("preview = %+v, want the new title", a)
			}
		}
	}
	if preview != 1 {
		t.Fatalf("preview rows = %d, want 1", preview)
	}

	// 3) An invalid links file reports invalid and stores nothing.
	for _, bad := range []map[string]any{
		artItem("link", "bad", "javascript:alert(1)", ""), artItem("branch", "b", "", "b"), artItem("doc", "nothing", "", ""),
	} {
		dfWrite(t, folder, "links.yaml", linksYAML(artSlots, bad))
		if text := dfSync(t, app, task.ID, "links.yaml"); !strings.HasPrefix(text, "accepted 0, pending user 0, invalid 1\nlinks.yaml: invalid") {
			t.Fatalf("sync of %v = %q, want links.yaml invalid", bad, text)
		}
	}
	stored := 0
	for _, a := range artifactsOf(t, app, task.ID).Artifacts {
		if a.ID != "" {
			stored++
		}
	}
	if stored != 2 {
		t.Fatalf("stored rows = %d, want the doc and the preview; the reported PR folds into the detected one", stored)
	}

	add := adewire.AddLinkArgs{TaskID: task.ID, Text: "Runbook https://wiki.example/runbook"}
	app.Contract(t, "ade-artifacts", "args:AdeTaskService.AddLink", add)
	added, err := app.W.AdeTask.AddLink(ctx, add)
	if err != nil || added.Artifact == nil || added.Artifact.ID == "" || added.Artifact.Source != "user" {
		t.Fatalf("AddLink = %+v, %v", added, err)
	}
	app.Contract(t, "ade-artifacts", "AdeTaskService.AddLink", added, artMask)
	for _, bad := range []string{"plain words", "ftp://x.example/f", "https://a.example https://b.example"} {
		if _, err := app.W.AdeTask.AddLink(ctx, adewire.AddLinkArgs{TaskID: task.ID, Text: bad}); err == nil {
			t.Fatalf("AddLink accepted %q", bad)
		}
	}
	rm := adewire.RemoveArtifactArgs{TaskID: task.ID, ID: doc.ID}
	app.Contract(t, "ade-artifacts", "args:AdeTaskService.RemoveArtifact", rm)
	if err := app.W.AdeTask.RemoveArtifact(ctx, rm); err != nil {
		t.Fatal(err)
	}
	br = branchOf(t, board(t, app), task.ID, rec.ID)
	if err := app.W.AdeTask.RemoveArtifact(ctx, adewire.RemoveArtifactArgs{TaskID: task.ID, ID: br.ID}); err == nil {
		t.Fatal("RemoveArtifact accepted a detected id")
	}
	after := artifactsOf(t, app, task.ID)
	if _, ok := findArtifact(after, "doc", "Design notes"); ok {
		t.Fatal("removed doc still listed")
	}
	if _, ok := findArtifact(after, "link", "Runbook"); !ok || len(after.Artifacts) != 6 {
		t.Fatalf("artifacts after add and remove = %+v", after.Artifacts)
	}
	if err := os.WriteFile(hold1, nil, 0o644); err != nil {
		t.Fatal(err)
	}
	waitSession(t, app, first.SessionID, "stopped")

	// 6) A failing host: the panel shows one gap.
	app.Restart()
	forge.SetOffline(true)
	app.WindowMgr.OpenWindow(shell.WindowRecord{Key: sessionWindow})
	second, err := app.W.AdeTask.TakeOver(ctx, adewire.TakeOverArgs{SessionID: first.SessionID})
	if err != nil {
		t.Fatal(err)
	}
	app.OpenLaunch(t, second)
	waitSession(t, app, second.SessionID, "running")
	// The panel's first answer shows no gap; the confirm learns the host is down and the next
	// answer has it.
	var gaps []adewire.ArtifactGap
	testx.WaitUntil(t, waitFor, func() bool {
		gaps = artifactsOf(t, app, task.ID).Gaps
		return len(gaps) > 0
	})
	if len(gaps) != 1 || gaps[0].Source != "host" || gaps[0].Repo != "api" {
		t.Fatalf("panel gaps = %+v, want one host gap for api", gaps)
	}
	if err := os.WriteFile(hold2, nil, 0o644); err != nil {
		t.Fatal(err)
	}
	waitSession(t, app, second.SessionID, "stopped")
	app.Contract(t, "ade-artifacts", "AdeTaskService.Artifacts#gap", artifactsOf(t, app, task.ID), artMask)

	// 7) An archived task keeps its archived PR, no deployment, no new row.
	forge.SetOffline(false)
	if err := app.W.AdeTask.ArchiveTask(ctx, adewire.ArchiveTaskArgs{TaskID: task.ID}); err != nil {
		t.Fatal(err)
	}
	app.Restart()
	forge.SetOffline(true)
	// The first answer has no gap (host kind unknown after a restart); the confirm job then pushes
	// the gap.
	var arch adewire.ArtifactsResult
	testx.WaitUntil(t, waitFor, func() bool {
		arch = artifactsOf(t, app, task.ID)
		return len(arch.Gaps) > 0
	})
	if a, ok := findArtifact(arch, "changeRequest", "Fix login"); !ok || a.Status != "open" || a.URL != artPRURL {
		t.Fatalf("archived PR = %+v in %+v", a, arch.Artifacts)
	}
	if _, ok := findArtifact(arch, "deployment", "prod"); ok {
		t.Fatal("archived task lists a deployment")
	}
	if _, ok := findArtifact(arch, "link", "Runbook"); !ok {
		t.Fatal("archived task lost its stored rows")
	}
	if _, err := app.W.AdeTask.AddLink(ctx, add); err == nil {
		t.Fatal("AddLink accepted an archived task")
	}
	app.Contract(t, "ade-artifacts", "AdeTaskService.Artifacts#archived", arch, artMask)
}

// An agent writes 201 links: the task keeps the cap, the refused pass says why and stores nothing.
func TestTaskArtifactsCapAtTwoHundred(t *testing.T) {
	const capN = agentmcp.MaxArtifactsPerTask
	var items []map[string]any
	for i := 0; i <= capN; i++ {
		items = append(items, artItem("link", "Link "+strconv.Itoa(i), "https://x.example/"+strconv.Itoa(i), ""))
	}
	renamed := append([]map[string]any{artItem("link", "Link 0 again", "https://x.example/0", "")}, items[1:capN]...)
	f := newTaskFixture(t, []fakeagent.Action{{Name: "done"}})
	folder := dfFolder(t, f.app, f.taskID)
	pass := func(links []map[string]any) string {
		dfWrite(t, folder, "links.yaml", linksYAML("", links...))
		return dfSync(t, f.app, f.taskID, "links.yaml")
	}

	if text := pass(items[:capN]); !strings.Contains(text, "accepted 1, pending user 0, invalid 0") {
		t.Fatalf("first 200 links reply = %q, want accepted", text)
	}
	if text := pass(items); !strings.Contains(text, "at most 200 links") {
		t.Fatalf("201st link reply = %q, want the cap message", text)
	}
	if text := pass(renamed); !strings.Contains(text, "accepted 1, pending user 0, invalid 0") {
		t.Fatalf("rename at the cap = %q, want accepted", text)
	}
	var stored, hasFirst, hasLast int
	for _, a := range artifactsOf(t, f.app, f.taskID).Artifacts {
		if a.Source == "agent" && strings.HasPrefix(a.URL, "https://x.example/") {
			stored++
			switch a.URL {
			case "https://x.example/0":
				hasFirst++
			case "https://x.example/" + strconv.Itoa(capN):
				hasLast++
			}
		}
	}
	if stored != capN || hasFirst != 1 || hasLast != 0 {
		t.Fatalf("stored %d (first %d, 201st %d), want %d with the first kept and the 201st refused", stored, hasFirst, hasLast, capN)
	}
}
