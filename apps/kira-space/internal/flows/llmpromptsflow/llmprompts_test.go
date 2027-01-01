package llmpromptsflow_test

import (
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"errors"
	"os"
	"path/filepath"
	"regexp"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/llmprompts"
	"github.com/kirathecat/kira-studio/internal/flowtest"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	corellm "github.com/kirathecat/kira-studio/internal/llmprompts"
)

const (
	scenario = "llm-prompts"
	editID   = llmprompts.ID("ade.step.sentBack")
	editText = "Step {{.Step}} is back with you: {{.Reason}}. Redo it."
	statusID = llmprompts.ID("headless.tool.finish_step.arg.status")
	wait     = 5 * time.Second
)

func find(t *testing.T, l llmprompts.PromptList, id llmprompts.ID) llmprompts.PromptView {
	t.Helper()
	for _, p := range l.Prompts {
		if p.ID == id {
			return p
		}
	}
	t.Fatalf("%s not listed", id)
	return llmprompts.PromptView{}
}

func list(t *testing.T, app *wireapp.App) llmprompts.PromptList {
	t.Helper()
	l, err := app.W.LlmPromptsSvc.List()
	if err != nil {
		t.Fatal(err)
	}
	return l
}

func failure(t *testing.T, err error) map[string]any {
	t.Helper()
	var ie *ipcerr.Error
	if !errors.As(err, &ie) {
		t.Fatalf("err = %v, want *ipcerr.Error", err)
	}
	out := map[string]any{"code": ie.Code, "message": ie.Message}
	if len(ie.Details) > 0 {
		var d any
		if err := json.Unmarshal(ie.Details, &d); err != nil {
			t.Fatal(err)
		}
		out["details"] = d
	}
	return out
}

// textHash is what a Save takes as the base of a change.
func textHash(text string) string {
	sum := sha256.Sum256([]byte(text))
	return hex.EncodeToString(sum[:])
}

// List returns every entry, all at their defaults on a fresh home.
func TestList(t *testing.T) {
	app := wireapp.New(t)
	l := list(t, app)
	if len(l.Prompts) != 140 {
		t.Fatalf("listed %d prompts, want 140", len(l.Prompts))
	}
	for _, p := range l.Prompts {
		if p.Overridden || p.Text != p.DefaultText || p.Hash != textHash(p.Text) {
			t.Fatalf("%s not at default: %+v", p.ID, p)
		}
	}
	app.Contract(t, scenario, "LlmPromptsService.List#entry", find(t, l, editID), flowtest.Omit("defaultText", "text"))
	app.Contract(t, scenario, "LlmPromptsService.List#brief", find(t, l, "space.session.brief"), flowtest.Omit("defaultText", "text"))
	preview, err := app.W.LlmPromptsSvc.Preview(llmprompts.PreviewArgs{ID: "space.session.brief"})
	if err != nil || len(preview.Errors) != 0 {
		t.Fatalf("preview of the brief = %+v, %v", preview, err)
	}
	app.Contract(t, scenario, "LlmPromptsService.Preview#brief", preview)
}

// Preview renders a draft without saving it and reports a broken one without failing.
func TestPreview(t *testing.T) {
	app := wireapp.New(t)
	draft := editText
	got, err := app.W.LlmPromptsSvc.Preview(llmprompts.PreviewArgs{ID: editID, Text: &draft})
	if err != nil {
		t.Fatal(err)
	}
	if len(got.Errors) != 0 || len(got.Parts) == 0 {
		t.Fatalf("preview = %+v", got)
	}
	app.Contract(t, scenario, "LlmPromptsService.Preview#parts", got)

	bad := "{{.Nope}}"
	got, err = app.W.LlmPromptsSvc.Preview(llmprompts.PreviewArgs{ID: statusID, Text: &bad})
	if err != nil || len(got.Errors) == 0 {
		t.Fatalf("preview of a bad draft = %+v, %v", got, err)
	}
	app.Contract(t, scenario, "LlmPromptsService.Preview#errors", got)
	if list(t, app).Revision != 0 {
		t.Fatal("preview changed the store")
	}
	_, err = app.W.LlmPromptsSvc.Preview(llmprompts.PreviewArgs{ID: "nope"})
	if code := failure(t, err)["code"]; code != string(ipcerr.CodeNotFound) {
		t.Fatalf("unknown id code = %v", code)
	}
}

// Save overrides a prompt, pushes the revision, and saving the default text resets it.
func TestSaveAndReset(t *testing.T) {
	app := wireapp.New(t)
	cur := find(t, list(t, app), editID)
	mark := app.Events.Mark()
	saved, err := app.W.LlmPromptsSvc.Save(llmprompts.SaveArgs{Changes: []llmprompts.Change{{ID: editID, Text: editText, BaseHash: cur.Hash}}})
	if err != nil {
		t.Fatal(err)
	}
	got := find(t, saved, editID)
	if !got.Overridden || got.Text != editText || got.DefaultText != cur.DefaultText || saved.Revision != 1 {
		t.Fatalf("saved = %+v, revision %d", got, saved.Revision)
	}
	if find(t, list(t, app), editID).Text != editText {
		t.Fatal("List does not return the override")
	}
	ev := app.Events.WaitAfter(t, mark, bridge.ChannelLlmPromptsChanged, nil, wait)
	app.Contract(t, scenario, "event:"+ev.Channel, ev.Data)
	app.Contract(t, scenario, "LlmPromptsService.Save#entry", got, flowtest.Mask("updatedAt"), flowtest.Omit("defaultText"))

	reset, err := app.W.LlmPromptsSvc.Save(llmprompts.SaveArgs{Changes: []llmprompts.Change{{ID: editID, Text: cur.DefaultText, BaseHash: got.Hash}}})
	if err != nil {
		t.Fatal(err)
	}
	if p := find(t, reset, editID); p.Overridden || p.Text != cur.DefaultText || reset.Revision != 2 {
		t.Fatalf("reset = %+v, revision %d", p, reset.Revision)
	}
}

// An invalid change is refused with its findings and changes nothing.
func TestSaveInvalid(t *testing.T) {
	app := wireapp.New(t)
	cur := find(t, list(t, app), statusID)
	mark := app.Events.Mark()
	_, err := app.W.LlmPromptsSvc.Save(llmprompts.SaveArgs{Changes: []llmprompts.Change{{ID: statusID, Text: "{{range .Results}}{{.Nope}}{{end}}", BaseHash: cur.Hash}}})
	app.Contract(t, scenario, "LlmPromptsService.Save#invalid", failure(t, err))
	if l := list(t, app); l.Revision != 0 || find(t, l, statusID).Overridden {
		t.Fatalf("invalid save changed the store: revision %d", l.Revision)
	}
	if n := len(app.Events.Since(mark, bridge.ChannelLlmPromptsChanged)); n != 0 {
		t.Fatalf("%d change pushes after a refused save", n)
	}
}

// A change made from a stale text is refused.
func TestSaveConflict(t *testing.T) {
	app := wireapp.New(t)
	cur := find(t, list(t, app), editID)
	if _, err := app.W.LlmPromptsSvc.Save(llmprompts.SaveArgs{Changes: []llmprompts.Change{{ID: editID, Text: editText, BaseHash: cur.Hash}}}); err != nil {
		t.Fatal(err)
	}
	_, err := app.W.LlmPromptsSvc.Save(llmprompts.SaveArgs{Changes: []llmprompts.Change{{ID: editID, Text: cur.DefaultText + " ", BaseHash: cur.Hash}}})
	if code := failure(t, err)["code"]; code != string(ipcerr.CodeConflict) {
		t.Fatalf("code = %v, want %s", code, ipcerr.CodeConflict)
	}
}

// An override of a prompt a release removed is dropped on load, so sync never meets an unknown id.
func TestLLMPromptsPruneUnknown(t *testing.T) {
	app := wireapp.New(t)
	path := filepath.Join(app.ConfigDir("prompts"), "llm-prompts.json")
	doc := `{"version":1,"revision":4,"overrides":{` +
		`"dbmcp.tool.kube_read":{"text":"x","defaultHash":"h","updatedAt":1},` +
		`"dbmcp.tool.api_request":{"text":"x","defaultHash":"h","updatedAt":1},` +
		`"` + string(editID) + `":{"text":"` + editText + `","defaultHash":"h","updatedAt":1}}}`
	if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(path, []byte(doc), 0o600); err != nil {
		t.Fatal(err)
	}
	if got := find(t, list(t, app), editID); !got.Overridden {
		t.Fatalf("kept override lost: %+v", got)
	}
	b, err := os.ReadFile(path)
	if err != nil {
		t.Fatal(err)
	}
	if strings.Contains(string(b), "kube_read") || strings.Contains(string(b), "api_request") || !strings.Contains(string(b), string(editID)) {
		t.Fatalf("file after load = %s", b)
	}
	var d struct {
		Overrides map[string]struct{ Text string }
	}
	if err := json.Unmarshal(b, &d); err != nil {
		t.Fatal(err)
	}
	texts := map[string]string{}
	for id, r := range d.Overrides {
		texts[id] = r.Text
	}
	if msg := corellm.ValidateOverrides(texts); msg != "" {
		t.Fatalf("sync validation = %q", msg)
	}
}

func previewText(t *testing.T, app *wireapp.App, args llmprompts.PreviewArgs) string {
	t.Helper()
	got, err := app.W.LlmPromptsSvc.Preview(args)
	if err != nil || len(got.Errors) != 0 {
		t.Fatalf("preview %s = %+v, %v", args.ID, got, err)
	}
	var b strings.Builder
	for _, p := range got.Parts {
		b.WriteString(p.Text)
		b.WriteString(p.Value)
	}
	return b.String()
}

var forbids = regexp.MustCompile(`(?i)\bnever\b|only through|not in bash|change nothing`)

// Space prompts offer paths and forbid none; the task worktree folder is offered where a task
// starts, a session begins or an agent compacts.
func TestSpacePromptsOffer(t *testing.T) {
	app := wireapp.New(t)
	// The bound list holds every app's prompts; which are Space's is the registry's fact.
	for _, in := range corellm.All() {
		if !slices.Contains(in.Apps, corellm.Space) {
			continue
		}
		if hit := forbids.FindString(previewText(t, app, llmprompts.PreviewArgs{ID: llmprompts.ID(in.ID)})); hit != "" {
			t.Errorf("%s forbids: %q", in.ID, hit)
		}
	}
	for id, want := range map[llmprompts.ID]bool{
		"headless.space.suffix": false, "space.compact.reminder": true, "ade.start.message": true,
		"space.session.brief": true,
	} {
		if got := strings.Contains(previewText(t, app, llmprompts.PreviewArgs{ID: id}), "Task worktree folder:"); got != want {
			t.Errorf("%s offers the worktree folder = %v, want %v", id, got, want)
		}
	}
}

// The git fragments are offers, not requirements: an override of the notice, the instructions and
// the reminder without them is accepted and stored valid.
func TestOverrideWithoutGitFragments(t *testing.T) {
	app := wireapp.New(t)
	const (
		suffixID = llmprompts.ID("headless.space.suffix")
		instrID  = llmprompts.ID("headless.space.instructions")
		remindID = llmprompts.ID("space.compact.reminder")
		suffix   = "Use git and gh as you see fit."
		instr    = "{{template \"space.rule.finish\"}}"
		remind   = "{{template \"space.rule.folder\" .}}\n{{template \"space.rule.links\"}}\n{{template \"space.rule.finish\"}}\n" +
			"{{template \"space.rule.playbooks\" .}}"
	)
	l := list(t, app)
	app.Contract(t, scenario, "LlmPromptsService.List#suffix", find(t, l, suffixID), flowtest.Omit("defaultText", "text"))
	draft := suffix
	got, err := app.W.LlmPromptsSvc.Preview(llmprompts.PreviewArgs{ID: suffixID, Text: &draft})
	if err != nil || len(got.Errors) != 0 {
		t.Fatalf("preview = %+v, %v", got, err)
	}
	app.Contract(t, scenario, "LlmPromptsService.Preview#suffixNoGit", got)
	saved, err := app.W.LlmPromptsSvc.Save(llmprompts.SaveArgs{Changes: []llmprompts.Change{
		{ID: suffixID, Text: suffix, BaseHash: find(t, l, suffixID).Hash},
		{ID: instrID, Text: instr, BaseHash: find(t, l, instrID).Hash},
		{ID: remindID, Text: remind, BaseHash: find(t, l, remindID).Hash},
	}})
	if err != nil {
		t.Fatal(err)
	}
	for _, id := range []llmprompts.ID{suffixID, instrID, remindID} {
		if p := find(t, saved, id); !p.Overridden || p.Invalid != "" {
			t.Fatalf("%s = %+v", id, p)
		}
	}
	app.Contract(t, scenario, "LlmPromptsService.Save#suffixNoGit", find(t, saved, suffixID), flowtest.Mask("updatedAt"), flowtest.Omit("defaultText"))
	if got := previewText(t, app, llmprompts.PreviewArgs{ID: suffixID}); got != suffix {
		t.Fatalf("suffix renders %q", got)
	}
	b, err := os.ReadFile(filepath.Join(app.ConfigDir("prompts"), "llm-prompts.json"))
	if err != nil {
		t.Fatal(err)
	}
	var d struct {
		Overrides map[string]struct{ Text string }
	}
	if err := json.Unmarshal(b, &d); err != nil {
		t.Fatal(err)
	}
	texts := map[string]string{}
	for id, r := range d.Overrides {
		texts[id] = r.Text
	}
	if msg := corellm.ValidateOverrides(texts); msg != "" {
		t.Fatalf("sync validation = %q", msg)
	}
}
