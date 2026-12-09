package adeflow_test

import (
	"slices"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/fakehost"
)

// Details links. Contract ade-details-links: tests/ui/ade-v2-details-links.spec.ts reads these.

const dlScenario = "ade-details-links"

var dlMask = flowharness.Mask("id", "createdAt", "updatedAt", "taskId")

func TestDetailsLinks(t *testing.T) {
	app, task, add := linkTask(t, "Links")
	stored := func(text, kind, ref, title string) adewire.Artifact {
		t.Helper()
		res := add(text)
		a := res.Artifact
		if res.Filed != "stored" || a == nil || a.Kind != kind || a.Ref != ref || a.Title != title || a.Source != "user" {
			t.Fatalf("AddLink(%q) = %+v (%+v), want stored %s ref %q title %q", text, res, a, kind, ref, title)
		}
		return *a
	}
	storedRows := func() int {
		n := 0
		for _, a := range artifactsOf(t, app, task.ID).Artifacts {
			if a.ID != "" {
				n++
			}
		}
		return n
	}

	if res := add("PAY-9"); res.Filed != "jira" || taskOf(t, board(t, app), task.ID).Jira.Key != "PAY-9" {
		t.Fatalf("PAY-9 = %+v, want the Jira slot", res)
	}
	if res := add("https://forge.test/acme/api/-/merge_requests/8"); res.Filed != "host" || res.Kind != "changeRequest" {
		t.Fatalf("host link = %+v, want the host slot", res)
	}
	stored("https://forge.test/acme/api/-/merge_requests/9", "changeRequest", "api!9", "api!9")
	stored("https://github.com/acme/api/tree/feat/x", "branch", "feat/x", "feat/x")
	docText := "Design notes https://docs.google.com/document/d/abc/edit"
	app.Contract(t, dlScenario, "args:AdeTaskService.AddLink", adewire.AddLinkArgs{TaskID: task.ID, Text: docText}, dlMask)
	docRes := add(docText)
	if docRes.Filed != "stored" || docRes.Artifact == nil || docRes.Kind != "doc" || docRes.Artifact.Title != "Design notes" {
		t.Fatalf("doc = %+v", docRes)
	}
	app.Contract(t, dlScenario, "AdeTaskService.AddLink", docRes, dlMask)
	doc := *docRes.Artifact
	runbook := stored("[Runbook](https://wiki.example/runbook)", "link", "", "Runbook")
	stored("https://jira.example.com/browse/PAY-12", "issue", "PAY-12", "PAY-12")

	n := storedRows()
	if res := add("PAY-9"); res.Filed != "known" || storedRows() != n {
		t.Fatalf("repeat key = %+v, rows %d -> %d, want known and no write", res, n, storedRows())
	}
	for _, bad := range []string{"just some words", "https://a.example https://b.example"} {
		if _, err := app.W.AdeTask.AddLink(ctx, adewire.AddLinkArgs{TaskID: task.ID, Text: bad}); errCode(err) != "E_BAD_REQUEST" {
			t.Fatalf("AddLink(%q) = %v, want E_BAD_REQUEST", bad, err)
		}
	}
	if storedRows() != n {
		t.Fatal("a refused line wrote a row")
	}

	edit := func(args adewire.EditLinkArgs) adewire.LinkResult {
		t.Helper()
		args.TaskID = task.ID
		res, err := app.W.AdeTask.EditLink(ctx, args)
		if err != nil {
			t.Fatalf("EditLink(%+v) = %v", args, err)
		}
		return res
	}
	res := edit(adewire.EditLinkArgs{Slot: "stored", ID: doc.ID, Text: "Design spec https://docs.google.com/document/d/abc/edit"})
	if res.Artifact == nil || res.Artifact.Title != "Design spec" || res.Artifact.URL != doc.URL {
		t.Fatalf("retitle = %+v", res)
	}
	runbookEdit := adewire.EditLinkArgs{TaskID: task.ID, Slot: "stored", ID: runbook.ID, Text: "https://wiki.example/runbook-v2"}
	app.Contract(t, dlScenario, "args:AdeTaskService.EditLink", runbookEdit, dlMask)
	res = edit(runbookEdit)
	if res.Artifact == nil || res.Artifact.URL != "https://wiki.example/runbook-v2" || res.Artifact.Title != "Runbook" {
		t.Fatalf("new url = %+v, want the title kept", res)
	}
	app.Contract(t, dlScenario, "AdeTaskService.EditLink", res, dlMask)
	if res = edit(adewire.EditLinkArgs{Slot: "stored", ID: runbook.ID, Kind: "doc"}); res.Artifact == nil || res.Artifact.Kind != "doc" {
		t.Fatalf("recategorise = %+v", res)
	}
	if _, err := app.W.AdeTask.EditLink(ctx, adewire.EditLinkArgs{TaskID: task.ID, Slot: "stored", ID: runbook.ID, Text: doc.URL}); errCode(err) != "E_BAD_REQUEST" {
		t.Fatalf("duplicate url = %v, want E_BAD_REQUEST", err)
	}

	edit(adewire.EditLinkArgs{Slot: "jira", Text: "PAY-10"})
	if got := taskOf(t, board(t, app), task.ID).Jira.Key; got != "PAY-10" {
		t.Fatalf("jira slot = %q, want PAY-10", got)
	}
	before := storedRows()
	if res = edit(adewire.EditLinkArgs{Slot: "host", Text: "https://wiki.example/x"}); res.Filed != "stored" || res.Artifact == nil || res.Artifact.Kind != "link" || res.Artifact.Title != "wiki.example/x" {
		t.Fatalf("host refile = %+v, want a stored link titled by host and path", res)
	}
	if tk := taskOf(t, board(t, app), task.ID); tk.HostURL != "" || storedRows() != before+1 {
		t.Fatalf("host slot %q, rows %d -> %d, want the slot cleared and one row added", tk.HostURL, before, storedRows())
	}

	cr, ok := findArtifact(artifactsOf(t, app, task.ID), "changeRequest", "api!9")
	if !ok {
		t.Fatal("stored change request missing")
	}
	if _, err := app.W.AdeTask.EditLink(ctx, adewire.EditLinkArgs{TaskID: task.ID, Slot: "stored", ID: "not-a-row", Text: "x " + cr.URL}); errCode(err) != "E_BAD_REQUEST" {
		t.Fatalf("unknown id = %v, want E_BAD_REQUEST", err)
	}
	app.Contract(t, dlScenario, "AdeTaskService.Artifacts", artifactsOf(t, app, task.ID), dlMask)

	// Edits to what the Jira or host slot shows are refused; a repeated key is known.
	if res := add("https://forge.test/acme/api/-/merge_requests/8"); res.Filed != "host" {
		t.Fatalf("host slot refill = %+v", res)
	}
	for _, text := range []string{"PAY-10", "https://jira.example.com/browse/PAY-10", "https://forge.test/acme/api/-/merge_requests/8"} {
		if _, err := app.W.AdeTask.EditLink(ctx, adewire.EditLinkArgs{TaskID: task.ID, Slot: "stored", ID: cr.ID, Text: text}); errCode(err) != "E_BAD_REQUEST" {
			t.Fatalf("edit to slot link %q = %v, want E_BAD_REQUEST", text, err)
		}
	}
	if res := add("PAY-20"); res.Filed != "stored" {
		t.Fatalf("bare key = %+v, want stored", res)
	}
	n = storedRows()
	if res := add("PAY-20"); res.Filed != "known" || storedRows() != n {
		t.Fatalf("repeat bare key = %+v, rows %d -> %d, want known and no write", res, n, storedRows())
	}
}

// J-LINK-010 (OQ-ADE-1): links differing only by scheme/host case, fragment or trailing slash are
// one artifact.
func TestLinkDedupeNormalisesURLs(t *testing.T) {
	app := flowharness.New(t)
	task, err := app.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{Title: "Dedupe"})
	if err != nil {
		t.Fatal(err)
	}
	for _, u := range []string{
		"https://wiki.example/x",
		"HTTPS://Wiki.Example/x/#frag",
		"https://wiki.example/x#other",
		"https://wiki.example/x?page=2",
	} {
		if _, err := app.W.AdeTask.AddLink(ctx, adewire.AddLinkArgs{TaskID: task.ID, Text: u}); err != nil {
			t.Fatalf("AddLink(%q): %v", u, err)
		}
	}
	var urls []string
	for _, a := range artifactsOf(t, app, task.ID).Artifacts {
		if strings.Contains(a.URL, "wiki.example") {
			urls = append(urls, a.URL)
		}
	}
	slices.Sort(urls)
	if want := []string{"https://wiki.example/x", "https://wiki.example/x?page=2"}; !slices.Equal(urls, want) {
		t.Fatalf("stored links = %v, want %v", urls, want)
	}
}

// link categories and faces. Contract ade-link-categories: tests/ui/ade-v2-link-categories.spec.ts
// reads these and draws the same rows.

const lcScenario = "ade-link-categories"

var lcMask = flowharness.Mask("id", "createdAt", "updatedAt", "taskId", "sessionId", "handoverId")

type lcRow struct {
	category string
	face     adewire.LinkFace
}

func TestLinkCategories(t *testing.T) {
	app := flowharness.New(t, flowharness.WithGitHost(fakehost.New()), flowharness.WithoutGh())
	saveWorkflow(t, app, "flow", flowYAML("flow", "  - id: work\n    name: Work\n    kind: manual\n    session: true\n"))
	task := createTask(t, app, "Categories", "flow")
	add := func(text string) {
		t.Helper()
		if _, err := app.W.AdeTask.AddLink(ctx, adewire.AddLinkArgs{TaskID: task.ID, Text: text}); err != nil {
			t.Fatalf("AddLink(%q) = %v", text, err)
		}
	}
	// Slots first, then stored user rows.
	add("https://acme.atlassian.net/browse/KIRA-1291")
	add("https://forge.test/acme/api/-/merge_requests/8")
	for _, text := range []string{
		"https://acme.atlassian.net/browse/KIRA-77",
		"PAY-12",
		"Plan https://www.notion.so/acme/plan",
		"https://acme.atlassian.net/wiki/spaces/PAY/pages/88213/Retry+policy",
		"https://docs.google.com/document/d/abc/edit",
		"https://acme.slack.com/archives/C1/p2",
		"https://teams.microsoft.com/l/message/x",
		"https://discord.com/channels/1/2",
		"Mock https://www.figma.com/file/abc",
		"https://miro.com/app/board/uXj",
		"https://status.acme.io:8443/health",
		"https://status.acme.io/",
	} {
		add(text)
	}

	// An agent row keeps its kind (a Figma URL filed as doc stays Docs).
	folder := dfFolder(t, app, task.ID)
	yaml := dfRead(t, folder, "links.yaml")
	dfWrite(t, folder, "links.yaml", strings.TrimRight(yaml, "\n")+"\n"+
		"  - {kind: doc, title: \"Spec board\", url: \"https://www.figma.com/file/spec\"}\n"+
		"  - {kind: doc, title: \"Checklist\", ref: \"ops/checklist.md\"}\n")
	if reply := dfSync(t, app, task.ID, "links.yaml"); !strings.HasPrefix(reply, "accepted 1, pending user 0, invalid 0") {
		t.Fatalf("links.yaml sync = %q", reply)
	}
	add("https://github.com/acme/api/tree/feat/x") // after the sync: links.yaml holds no branch rows
	// A note holds a Slack link: found, filed under Chat.
	if _, err := app.W.AdeTask.AddNote(ctx, adewire.AddNoteArgs{TaskID: task.ID, Body: "Thread https://acme.slack.com/archives/C9/p1"}); err != nil {
		t.Fatal(err)
	}

	res := artifactsOf(t, app, task.ID)
	app.Contract(t, lcScenario, "AdeTaskService.Artifacts", res, lcMask)
	app.Contract(t, lcScenario, "AdeTaskService.Board#task", taskOf(t, board(t, app), task.ID), flowharness.Mask(
		"id", "createdAt", "workflowId", "entryStepId", "branchIds", "runs", "since", "statusStep", "statusBy", "handoverDrafts"))

	web := func(host, primary string, mono bool, secondary string) adewire.LinkFace {
		return adewire.LinkFace{Host: host, HostKind: "web", Primary: primary, Mono: mono, Secondary: secondary}
	}
	want := map[string]lcRow{
		"https://forge.test/acme/api/-/merge_requests/8":                      {"changeRequest", web("forge.test", "api!8", true, "")},
		"https://acme.atlassian.net/browse/KIRA-77":                           {"issue", web("acme.atlassian.net", "KIRA-77", true, "")},
		"https://www.notion.so/acme/plan":                                     {"docs", web("notion.so", "Plan", false, "")},
		"https://acme.atlassian.net/wiki/spaces/PAY/pages/88213/Retry+policy": {"docs", web("acme.atlassian.net", "wiki/spaces/PAY/pages/88213/Retry+policy", true, "")},
		"https://docs.google.com/document/d/abc/edit":                         {"docs", web("docs.google.com", "document/d/abc/edit", true, "")},
		"https://www.figma.com/file/spec":                                     {"docs", web("figma.com", "Spec board", false, "")},
		"https://acme.slack.com/archives/C1/p2":                               {"chat", web("acme.slack.com", "archives/C1/p2", true, "")},
		"https://teams.microsoft.com/l/message/x":                             {"chat", web("teams.microsoft.com", "l/message/x", true, "")},
		"https://discord.com/channels/1/2":                                    {"chat", web("discord.com", "channels/1/2", true, "")},
		"https://acme.slack.com/archives/C9/p1":                               {"chat", web("acme.slack.com", "archives/C9/p1", true, "")},
		"https://www.figma.com/file/abc":                                      {"design", web("figma.com", "Mock", false, "")},
		"https://miro.com/app/board/uXj":                                      {"design", web("miro.com", "app/board/uXj", true, "")},
		"https://status.acme.io:8443/health":                                  {"other", web("status.acme.io:8443", "health", true, "")},
		"https://status.acme.io":                                              {"other", web("status.acme.io", "/", true, "")},
		"https://github.com/acme/api/tree/feat/x": {"branch", adewire.LinkFace{
			Host: "github.com/acme/api", HostKind: "code", Primary: "feat/x", Mono: true}},
	}
	got := map[string]adewire.Artifact{}
	for _, a := range res.Artifacts {
		if a.URL != "" {
			got[a.URL] = a
		}
	}
	for url, w := range want {
		a, ok := got[url]
		if !ok {
			t.Errorf("%s: no row", url)
			continue
		}
		if a.Category != w.category || a.Face != w.face {
			t.Errorf("%s: category %q face %+v, want %q %+v", url, a.Category, a.Face, w.category, w.face)
		}
	}
	// Urlless rows: a stored Jira key, and an agent document with only a ref.
	for _, tc := range []struct {
		kind, title string
		category    string
		face        adewire.LinkFace
	}{
		{"issue", "PAY-12", "issue", adewire.LinkFace{HostKind: "jira", Primary: "PAY-12", Mono: true}},
		{"doc", "Checklist", "docs", adewire.LinkFace{Primary: "Checklist", Secondary: "ops/checklist.md"}},
	} {
		a, ok := findArtifact(res, tc.kind, tc.title)
		if !ok || a.Category != tc.category || a.Face != tc.face {
			t.Errorf("%s %q: %+v (found %v), want category %q face %+v", tc.kind, tc.title, a, ok, tc.category, tc.face)
		}
	}
	if jf := taskOf(t, board(t, app), task.ID).Jira.Face; jf != web("acme.atlassian.net", "KIRA-1291", true, "") {
		t.Errorf("Jira.Face = %+v", jf)
	}
	// The found row is in the list too: Source notes, Chat.
	if a := got["https://acme.slack.com/archives/C9/p1"]; a.Source != "notes" {
		t.Errorf("found row = %+v, want source notes", a)
	}
}

// A taken URL is refused or known whatever its case or fragment; no row is overwritten or dropped.
func TestLinkTakenURLNormalised(t *testing.T) {
	app, task, add := linkTask(t, "Taken")
	rows := func() []adewire.Artifact {
		t.Helper()
		var out []adewire.Artifact
		for _, a := range artifactsOf(t, app, task.ID).Artifacts {
			if a.ID != "" {
				out = append(out, a)
			}
		}
		return out
	}
	host := "https://forge.test/acme/api/-/merge_requests/8"
	if res := add(host); res.Filed != "host" {
		t.Fatalf("host slot = %+v", res)
	}
	add("https://wiki.example/a")
	b := add("https://wiki.example/b").Artifact
	design := add("Design v2 https://wiki.example/doc").Artifact
	if b == nil || design == nil {
		t.Fatal("stored rows missing")
	}
	n := len(rows())

	// Edit onto a URL another row holds, differing by case and fragment.
	if _, err := app.W.AdeTask.EditLink(ctx, adewire.EditLinkArgs{TaskID: task.ID, Slot: "stored", ID: b.ID, Text: "https://WIKI.example/a#frag"}); errCode(err) != "E_BAD_REQUEST" {
		t.Fatalf("edit onto taken url = %v, want E_BAD_REQUEST", err)
	}
	// Re-adding a stored URL keeps the row as it was.
	if res := add("https://Wiki.example/doc#top"); res.Filed != "known" || len(rows()) != n {
		t.Fatalf("re-add = %+v, rows %d -> %d, want known and no write", res, n, len(rows()))
	}
	for _, a := range rows() {
		if a.ID == design.ID && a.Title != "Design v2" {
			t.Fatalf("title = %q, want Design v2 kept", a.Title)
		}
	}
	// Refiling the host slot onto a stored URL is refused and the slot stays.
	if _, err := app.W.AdeTask.EditLink(ctx, adewire.EditLinkArgs{TaskID: task.ID, Slot: "host", Text: "https://wiki.example/a#x"}); errCode(err) != "E_BAD_REQUEST" {
		t.Fatalf("host refile onto stored url = %v, want E_BAD_REQUEST", err)
	}
	if got := taskOf(t, board(t, app), task.ID).HostURL; got != host {
		t.Fatalf("host slot = %q, want %q kept", got, host)
	}
}
