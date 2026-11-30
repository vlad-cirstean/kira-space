package adeflow_test

import (
	"encoding/json"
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

// P409 task artifacts. Contract ade-artifacts: tests/ui/ade-v2-artifacts.spec.ts reads these.

const (
	artBranch  = "feat/api-work"
	artPRURL   = "https://forge.test/acme/api/-/merge_requests/7"
	artIssue   = "https://forge.test/acme/api/-/issues/3"
	artPreview = "https://preview.example/1"
)

var artMask = flowharness.Mask("id", "createdAt", "ref", "secondary", "taskId", "sessionId")

// reportFiles is links.yaml with the slots the task already holds plus the items.
func reportFiles(items ...map[string]any) map[string]string {
	return map[string]string{"links.yaml": linksYAML(artSlots, items...)}
}

// reportCall saves reportFiles with no tool call: the watcher or the finish flush applies it.
func reportCall(items ...map[string]any) fakeagent.MCPCall {
	return fakeagent.MCPCall{Files: reportFiles(items...)}
}

// artSlots keeps the Jira and PR slots TestTaskArtifacts sets, so a rewrite of links.yaml does not clear them.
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

// mcpReply reads a recorded tool result: the isError text, or the listing a finishing call appended.
func mcpReply(t *testing.T, app *flowharness.App, name string) (text string, list agentmcp.TaskArtifacts) {
	t.Helper()
	var raw []byte
	testx.WaitUntil(t, waitFor, func() bool {
		var err error
		raw, err = os.ReadFile(filepath.Join(app.FakeDir, name))
		return err == nil && json.Valid(raw)
	})
	var errRes struct {
		IsError bool   `json:"isError"`
		Text    string `json:"text"`
	}
	if json.Unmarshal(raw, &errRes) == nil && errRes.IsError {
		return errRes.Text, list
	}
	var blocks []struct {
		Text string `json:"text"`
	}
	if err := json.Unmarshal(raw, &blocks); err != nil {
		t.Fatalf("%s: %v\n%s", name, err, raw)
	}
	texts := make([]string, 0, len(blocks))
	for _, b := range blocks {
		if _, body, ok := strings.Cut(b.Text, "\n"); ok && strings.HasPrefix(body, "{") {
			if err := json.Unmarshal([]byte(body), &list); err != nil {
				t.Fatalf("%s: listing: %v", name, err)
			}
			return b.Text, list
		}
		texts = append(texts, b.Text)
	}
	return strings.Join(texts, "\n"), list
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
	ready, hold1, hold2 := filepath.Join(dir, "ready"), filepath.Join(dir, "hold1"), filepath.Join(dir, "hold2")
	finish := stateCall("step.finish", map[string]any{"status": "done"})
	design := artItem("doc", "Design notes", "", "docs/design.md")
	thePR := artItem("link", "The PR", artPRURL, "")
	forge := fakehost.New()
	forge.AddChangeRequest(githost.ChangeRequest{
		Number: 7, Title: "Fix login", State: "open", HeadRef: artBranch, HeadOwner: "acme", BaseRef: "main", URL: artPRURL,
	})
	f := newRunFixtureWith(t, []fakeagent.Action{
		// The first report is saved before the shell: the watcher applies it while the run waits. The
		// second renames the preview and is applied by the finish flush.
		{TaskFiles: reportFiles(design, artItem("deployment", "Preview", artPreview, ""), thePR),
			Sh: rvImplement + " && until [ -f " + ready + " ]; do sleep 0.1; done", MCP: []fakeagent.MCPCall{
				reportCall(design, artItem("deployment", "Preview env", artPreview, ""), thePR),
				finish,
			}, Name: "nofinish"},
		{MCP: []fakeagent.MCPCall{sessionCall(false)}, WaitFile: hold1},
		{MCP: []fakeagent.MCPCall{sessionCall(false)}, WaitFile: hold2},
	}, agentStep("one", "")+manualStep, flowharness.WithGitHost(forge), flowharness.WithoutGh(), flowharness.WithTrackerGrace(time.Second))
	app := f.app
	gitOut(t, f.repo.Dir, "remote", "set-url", "origin", "https://forge.test/acme/api.git")

	hostURL := artIssue
	if _, err := app.W.AdeTask.UpdateTask(ctx, adewire.UpdateTaskArgs{TaskID: f.taskID, Patch: adewire.TaskPatch{
		HostURL: &hostURL, Jira: &adewire.Jira{Key: "KIRA-12", URL: "https://jira.test/browse/KIRA-12"},
	}}); err != nil {
		t.Fatal(err)
	}
	f.start(t, artBranch)
	testx.WaitUntil(t, waitFor, func() bool {
		return branchOf(t, board(t, app), f.taskID, f.repoID).Ahead == 1
	})
	// main holds the branch tip, so the prod script's HEAD contains it.
	gitOut(t, f.repo.Dir, "merge", "-q", "--ff-only", artBranch)
	setRepoFile(t, app, f.repoID, func(rf *repocfg.File) {
		rf.Environments = []repocfg.Environment{{Name: "prod", DeployedSHAScript: "git rev-parse HEAD"}}
	})
	testx.WaitUntil(t, waitFor, func() bool {
		br := branchOf(t, board(t, app), f.taskID, f.repoID)
		return len(br.Deployments) == 1 && br.Deployments[0].Status == "deployed"
	})
	// The panel's gather answers from caches; its background confirm warms the repo's change-request
	// cache with the host's PR, which the quick finish reply reads.
	testx.WaitUntil(t, waitFor, func() bool {
		_, ok := findArtifact(artifactsOf(t, app, f.taskID), "changeRequest", "Fix login")
		return ok
	})
	if err := os.WriteFile(ready, nil, 0o644); err != nil {
		t.Fatal(err)
	}
	waitRun(t, app, f.taskID, "one", "done")

	// 1. The finishing reply is built from local data: the cached PR, the branch, the stored rows, the
	// no deployment detected from git and no gap. The reported PR folds into the PR.
	_, list := mcpReply(t, app, "mcp-step.finish-1.json")
	kinds := map[string]int{}
	for _, a := range list.Artifacts {
		kinds[a.Kind]++
	}
	if kinds["changeRequest"] != 1 || kinds["issue"] != 1 || kinds["branch"] != 1 || kinds["deployment"] != 1 || kinds["doc"] != 1 || kinds["link"] != 0 || len(list.Artifacts) != 5 {
		t.Fatalf("step.finish artifacts = %+v", list.Artifacts)
	}
	if len(list.Gaps) != 0 {
		t.Fatalf("gaps = %+v, want none: the finish reply makes no host or git call", list.Gaps)
	}
	res := artifactsOf(t, app, f.taskID)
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

	// 2. Reporting the same URL again updates the row.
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

	// 3. An invalid links.yaml is reported as invalid and stores nothing.
	folder := dfFolder(t, app, f.taskID)
	for _, bad := range []map[string]any{
		artItem("link", "bad", "javascript:alert(1)", ""), artItem("branch", "b", "", "b"), artItem("doc", "nothing", "", ""),
	} {
		dfWrite(t, folder, "links.yaml", linksYAML(artSlots, bad))
		if text := dfSync(t, app, f.taskID, "links.yaml"); !strings.HasPrefix(text, "accepted 0, pending user 0, invalid 1\nlinks.yaml: invalid") {
			t.Fatalf("sync of %v = %q, want links.yaml invalid", bad, text)
		}
	}
	stored := 0
	for _, a := range artifactsOf(t, app, f.taskID).Artifacts {
		if a.ID != "" {
			stored++
		}
	}
	if stored != 2 {
		t.Fatalf("stored rows = %d, want the doc and the preview; the reported PR folds into the detected one", stored)
	}

	// 4. The bridge adds a user row, removes one, and refuses a detected id.
	add := adewire.AddLinkArgs{TaskID: f.taskID, Text: "Runbook https://wiki.example/runbook"}
	app.Contract(t, "ade-artifacts", "args:AdeTaskService.AddLink", add)
	added, err := app.W.AdeTask.AddLink(ctx, add)
	if err != nil || added.Artifact == nil || added.Artifact.ID == "" || added.Artifact.Source != "user" {
		t.Fatalf("AddLink = %+v, %v", added, err)
	}
	app.Contract(t, "ade-artifacts", "AdeTaskService.AddLink", added, artMask)
	for _, bad := range []string{"plain words", "ftp://x.example/f", "https://a.example https://b.example"} {
		if _, err := app.W.AdeTask.AddLink(ctx, adewire.AddLinkArgs{TaskID: f.taskID, Text: bad}); err == nil {
			t.Fatalf("AddLink accepted %q", bad)
		}
	}
	rm := adewire.RemoveArtifactArgs{TaskID: f.taskID, ID: doc.ID}
	app.Contract(t, "ade-artifacts", "args:AdeTaskService.RemoveArtifact", rm)
	if err := app.W.AdeTask.RemoveArtifact(ctx, rm); err != nil {
		t.Fatal(err)
	}
	br := branchOf(t, board(t, app), f.taskID, f.repoID)
	if err := app.W.AdeTask.RemoveArtifact(ctx, adewire.RemoveArtifactArgs{TaskID: f.taskID, ID: br.ID}); err == nil {
		t.Fatal("RemoveArtifact accepted a detected id")
	}
	after := artifactsOf(t, app, f.taskID)
	if _, ok := findArtifact(after, "doc", "Design notes"); ok {
		t.Fatal("removed doc still listed")
	}
	if _, ok := findArtifact(after, "link", "Runbook"); !ok || len(after.Artifacts) != 6 {
		t.Fatalf("artifacts after add and remove = %+v", after.Artifacts)
	}

	// 5. An interactive session that saves nothing leaves the links as they are.
	app.WindowMgr.OpenWindow(shell.WindowRecord{Key: sessionWindow})
	launch, err := app.W.AdeTask.LaunchStep(ctx, adewire.LaunchStepArgs{TaskID: f.taskID})
	if err != nil {
		t.Fatal(err)
	}
	openLaunch(t, app, launch)
	waitSession(t, app, launch.SessionID, "running")
	if got := artifactsOf(t, app, f.taskID); len(got.Artifacts) != len(after.Artifacts) {
		t.Fatalf("artifacts after an idle session = %+v, want %+v", got.Artifacts, after.Artifacts)
	}
	if err := os.WriteFile(hold1, nil, 0o644); err != nil {
		t.Fatal(err)
	}
	waitSession(t, app, launch.SessionID, "stopped")

	// 6. A host that fails leaves no gap in the agent's reply (it never asks); the panel still shows one.
	app.Restart()
	forge.SetOffline(true)
	app.WindowMgr.OpenWindow(shell.WindowRecord{Key: sessionWindow})
	second, err := app.W.AdeTask.LaunchStep(ctx, adewire.LaunchStepArgs{TaskID: f.taskID})
	if err != nil {
		t.Fatal(err)
	}
	openLaunch(t, app, second)
	waitSession(t, app, second.SessionID, "running")
	// The panel's first answer reads caches and shows no gap; the confirm learns the host is down,
	// pushes the task, and the next answer carries the gap.
	var gaps []adewire.ArtifactGap
	testx.WaitUntil(t, waitFor, func() bool {
		gaps = artifactsOf(t, app, f.taskID).Gaps
		return len(gaps) > 0
	})
	if len(gaps) != 1 || gaps[0].Source != "host" || gaps[0].Repo != "api" {
		t.Fatalf("panel gaps = %+v, want one host gap for api", gaps)
	}
	if err := os.WriteFile(hold2, nil, 0o644); err != nil {
		t.Fatal(err)
	}
	waitSession(t, app, second.SessionID, "stopped")
	app.Contract(t, "ade-artifacts", "AdeTaskService.Artifacts#gap", artifactsOf(t, app, f.taskID), artMask)

	// 7. An archived task keeps its PR from the archive snapshot, no deployment, and takes no new row.
	forge.SetOffline(false)
	if err := app.W.AdeTask.ArchiveTask(ctx, adewire.ArchiveTaskArgs{TaskID: f.taskID}); err != nil {
		t.Fatal(err)
	}
	app.Restart()
	forge.SetOffline(true)
	// The first answer carries no gap (the host kind is unknown after a restart); the confirm job
	// learns the host is down and pushes, and the next answer has it.
	var arch adewire.ArtifactsResult
	testx.WaitUntil(t, waitFor, func() bool {
		arch = artifactsOf(t, app, f.taskID)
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

// J-LINK-011: an agent writes 201 links. The task keeps exactly the cap, the refused pass says why and
// stores nothing, and no earlier link is dropped.
func TestTaskArtifactsCapAtTwoHundred(t *testing.T) {
	const capN = agentmcp.MaxArtifactsPerTask
	var items []map[string]any
	for i := 0; i <= capN; i++ {
		items = append(items, artItem("link", "Link "+strconv.Itoa(i), "https://x.example/"+strconv.Itoa(i), ""))
	}
	// The first 200 are accepted; the 201st is refused; a rename of a known link at the cap is accepted.
	renamed := append([]map[string]any{artItem("link", "Link 0 again", "https://x.example/0", "")}, items[1:capN]...)
	f := newRunFixture(t, []fakeagent.Action{{Name: "done"}}, agentStep("one", ""))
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
