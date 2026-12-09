package proofflow

import (
	"encoding/json"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/proof"
)

func markdownStep(desc, text string) map[string]any {
	return map[string]any{"description": desc, "view": "markdown", "source": "markdown", "data": map[string]any{"text": text}}
}

func mermaidFence(src string) string { return "```mermaid\n" + src + "\n```" }

const (
	barChart = "xychart-beta\n  title \"Errors by service\"\n  x-axis [api, web]\n  y-axis \"errors\" 0 --> 6\n  bar [3, 5]"
	pieChart = "pie title Share of 5xx\n  \"/checkout\" : 5\n  \"/login\" : 2"
)

func tableBarText(rows ...string) string {
	return "Errors by service\r\n\r\n| service | errors |\r\n| --- | --- |\r\n" + strings.Join(rows, "\r\n") + "\r\n\r\n" + mermaidFence(barChart) + "\r\n\r\n"
}

func stepText(t *testing.T, f *fixture, id string, rev, ordinal int) (proof.StepDetail, string) {
	t.Helper()
	st, err := f.app.W.Proof.Step(bridge.ProofStepArgs{SessionID: id, Rev: rev, Ordinal: ordinal})
	if err != nil {
		t.Fatal(err)
	}
	var p struct{ Text string }
	if err := json.Unmarshal(st.Data, &p); err != nil {
		t.Fatal(err)
	}
	return st, p.Text
}

func TestProofMarkdown(t *testing.T) {
	f := newFixture(t)
	f.save(t, "Error report",
		markdownStep("Errors by service", tableBarText("| api | 3 |", "| web | 5 |")),
		markdownStep("Share of 5xx", "Share by endpoint.\n\n"+mermaidFence(pieChart)),
		markdownStep("Checkout flow", mermaidFence("flowchart TD\n  Cart --> Checkout\n  Checkout --> Paid")),
		markdownStep("Pay call", mermaidFence("sequenceDiagram\n  Browser->>API: POST /pay\n  API->>DB: insert")),
	)
	id := f.idOf(t, "Error report")
	f.app.Contract(t, "proof-markdown", "AdeTaskService.TaskProofs", f.proofs(t), maskIDs)
	det := session(t, f.app, id)
	f.app.Contract(t, "proof-markdown", "ProofService.Session", det, maskIDs)
	if len(det.Current.Steps) != 4 {
		t.Fatalf("steps = %d, want 4", len(det.Current.Steps))
	}
	rev := det.Current.Rev
	for i, key := range []string{"table-bar", "pie", "flowchart", "sequence"} {
		st, text := stepText(t, f, id, rev, i+1)
		if st.View != "markdown" {
			t.Fatalf("step %d view = %q, want markdown", i+1, st.View)
		}
		if strings.Contains(text, "\r") || strings.HasSuffix(text, "\n") {
			t.Fatalf("step %d text not normalized: %q", i+1, text)
		}
		f.app.Contract(t, "proof-markdown", "ProofService.Step#"+key, st, maskIDs)
	}

	set := func(ordinal int, top float64) error {
		return f.app.W.Proof.SetViewState(bridge.ProofSetViewStateArgs{SessionID: id, Rev: rev, Ordinal: ordinal, State: proof.ViewState{ResultScrollTop: top, ResultScrollLeft: 8}})
	}
	if err := set(1, 120); err != nil {
		t.Fatal(err)
	}
	if err := set(2, 40); err != nil {
		t.Fatal(err)
	}
	if err := set(2, -1); err == nil {
		t.Fatal("negative scroll accepted")
	}
	vs, err := f.app.W.Proof.ViewState(bridge.ProofRevArgs{SessionID: id, Rev: rev})
	if err != nil || len(vs) != 2 {
		t.Fatalf("ViewState = %+v, %v; want two entries", vs, err)
	}
	f.app.Contract(t, "proof-markdown", "ProofService.ViewState#scroll", vs, maskIDs)

	replaced := markdownStep("Errors by service", tableBarText("| api | 3 |", "| web | 5 |", "| worker | 0 |"))
	replaced["replacesOrdinal"] = 1
	edited := []map[string]any{replaced}
	for o := 2; o <= 4; o++ {
		edited = append(edited, map[string]any{"keepOrdinal": o})
	}
	f.newest(t)
	f.edit(t, "Error report", edited...)
	det = session(t, f.app, id)
	if det.Pending == nil {
		t.Fatal("no pending revision")
	}
	f.app.Contract(t, "proof-markdown", "ProofService.Session#pending", det, maskIDs)
	st, text := stepText(t, f, id, det.Pending.Rev, 1)
	if !strings.Contains(text, "| worker | 0 |") {
		t.Fatalf("pending text = %q, want the new row", text)
	}
	f.app.Contract(t, "proof-markdown", "ProofService.Step#table-bar-new", st, maskIDs)

	if err := f.app.W.Proof.AcceptEdit(bridge.ProofAcceptArgs{SessionID: id, Token: det.Pending.Token}); err != nil {
		t.Fatal(err)
	}
	det = session(t, f.app, id)
	vs, err = f.app.W.Proof.ViewState(bridge.ProofRevArgs{SessionID: id, Rev: det.Current.Rev})
	if err != nil || len(vs) != 1 || vs[0].Ordinal != 2 || vs[0].State.ResultScrollTop != 40 {
		t.Fatalf("view state after accept = %+v, %v; want step 2's scroll only", vs, err)
	}
}

func TestProofMarkdownRefused(t *testing.T) {
	f := newFixture(t)
	nine := strings.Repeat(mermaidFence(pieChart)+"\n\n", 9)
	refused := []struct{ name, text, want string }{
		{"raw HTML block", "intro\n\n<div>hi</div>", "line 3: raw HTML is not shown"},
		{"inline HTML", "text with <b>bold</b>", "line 1: raw HTML is not shown"},
		{"image", "intro\n\n![shot](shot.png)", "line 3: images are not shown"},
		{"link", "one\ntwo [docs](https://example.test)", "line 2: links are not shown"},
		{"autolink", "intro\n\n<https://example.test>", "line 3: links are not shown"},
		{"mermaid in a list", "- item\n  " + strings.ReplaceAll(mermaidFence("pie\n  \"a\" : 1"), "\n", "\n  "), "line 2: a mermaid block must start at the left margin"},
		{"unknown mermaid type", mermaidFence("sankey-beta\n  a,b,1"), "line 1: mermaid block 1: must start with one of"},
		{"init directive", mermaidFence("pie\n  %%{init: {}}%%\n  \"a\" : 1"), "mermaid block 1: %%{...}%% directives are not allowed"},
		{"click", mermaidFence("flowchart TD\n  A --> B\n  click A cb"), "mermaid block 1: click lines are not allowed"},
		{"url", mermaidFence("flowchart TD\n  A --> B\n  style A fill:url(#x)"), "mermaid block 1: CSS url() and @import are not allowed"},
		{"front matter", mermaidFence("---\ntitle: x\n---\nflowchart TD\n  A --> B"), "mermaid block 1: front matter is not allowed"},
		{"second block bad", mermaidFence(pieChart) + "\n\n" + mermaidFence("flowchart TD\n  A --> B\n  click A cb"), "line 7: mermaid block 2: click lines"},
		{"nine blocks", nine, "9 mermaid blocks; the limit is 8"},
		{"too many bytes", strings.Repeat("a", 60_001), "data.text must be 1-60000 bytes"},
		{"too many lines", strings.Repeat("a\n", 2_001), "data.text holds 2001 lines; the limit is 2000"},
		{"control character", "one\ntwo\x01", "line 2: control characters are not allowed"},
		{"empty", "  \n", "data.text must be 1-60000 bytes"},
	}
	for _, c := range refused {
		msg := f.saveFail(t, "Bad markdown", markdownStep("bad", c.text))
		if !strings.Contains(msg, c.want) {
			t.Errorf("%s: message = %q, want %q", c.name, msg, c.want)
		}
	}
	for view, want := range map[string]string{
		"chart":   "view chart was removed. Write a markdown step",
		"diagram": "view diagram was removed. Write a markdown step",
	} {
		msg := f.saveFail(t, "Old view", map[string]any{"description": "old", "view": view, "data": map[string]any{"source": "flowchart TD"}})
		if !strings.Contains(msg, want) {
			t.Errorf("view %s: message = %q, want %q", view, msg, want)
		}
	}
}
