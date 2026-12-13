package adeflow_test

import (
	"strconv"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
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
