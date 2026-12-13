package adeflow

import (
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
)

const implementLib = `id: implement
name: Implement
kind: agent
runs_on: each repo
timeout: 30m
prompt: |
  Implement the task.
allowed_tools:
  - Bash(git *)
settings:
  claude:
    auto_compact_window: 200000
results:
  - id: done
    ok: true
  - id: failed
    ok: false
`

func libReader(t *testing.T, files map[string]string) *Reader {
	t.Helper()
	root := t.TempDir()
	lib := &StepLibrary{Dir: filepath.Join(root, "steps")}
	if err := os.MkdirAll(lib.Dir, 0o755); err != nil {
		t.Fatal(err)
	}
	for name, src := range files {
		if err := os.WriteFile(filepath.Join(lib.Dir, name), []byte(src), 0o644); err != nil {
			t.Fatal(err)
		}
	}
	return &Reader{Dir: filepath.Join(root, "workflows"), Steps: lib}
}

func parseRef(t *testing.T, r *Reader, items string) (adewire.Workflow, *adewire.WorkflowError) {
	t.Helper()
	wf, werr := ParseWith([]byte(head+items), r.Steps.lookup())
	if werr != nil {
		return adewire.Workflow{}, werr
	}
	return wf, nil
}

func TestReference_resolve(t *testing.T) {
	r := libReader(t, map[string]string{"implement.yaml": implementLib})
	wf, werr := parseRef(t, r, `  - step: implement
    prompt_extra: |
      Also update CHANGELOG.md.
    timeout: 2h
    settings:
      claude:
        auto_compact_window: 300000
    routes: { failed: fix }
  - id: fix
    name: Fix
    kind: manual
`)
	if werr != nil {
		t.Fatalf("%+v", werr)
	}
	s := wf.Steps[0]
	if s.ID != "implement" || s.Use != "implement" || s.Timeout != "2h" || s.Prompt != "Implement the task." || s.PromptExtra != "Also update CHANGELOG.md." {
		t.Fatalf("%+v", s)
	}
	if s.Settings["claude"]["auto_compact_window"] != "300000" || len(s.AllowedTools) != 1 {
		t.Fatalf("override replaced a list or merged wrong: %+v", s)
	}
	if got := s.Results[1]; got.Next != "fix" || got.Loop {
		t.Fatalf("route: %+v", got)
	}
}

func TestReference_errors(t *testing.T) {
	r := libReader(t, map[string]string{"implement.yaml": implementLib, "bad.yaml": "id: bad\nname: B\nkind: agent\n"})
	cases := []struct{ name, items, msg string }{
		{"missing library step", "  - step: nope\n", `library step "nope" does not exist`},
		{"invalid library step", "  - step: bad\n", `library step "bad" is invalid`},
		{"kind override", "  - step: implement\n    kind: script\n", "kind comes from library step"},
		{"routes and results", "  - step: implement\n    routes: {failed: end}\n    results:\n      - id: done\n        ok: true\n", "routes and results cannot both be set"},
		{"unknown route result", "  - step: implement\n    routes: {nope: end}\n", `the library step has no result "nope"`},
		{"prompt_extra on manual without session", "  - step: implement\n    prompt_extra: x\n    smart_script: s\n", "prompt_extra needs"},
		{"inline refuses prompt_extra", "  - id: a\n    name: A\n    kind: manual\n    prompt_extra: x\n", `unknown key "prompt_extra"`},
		{"duplicate id", "  - step: implement\n  - step: implement\n", "already used by another step"},
	}
	for _, c := range cases {
		_, werr := parseRef(t, r, c.items)
		if werr == nil || !strings.Contains(werr.Message, c.msg) {
			t.Errorf("%s: %+v, want %q", c.name, werr, c.msg)
		}
	}
	if _, werr := parseRef(t, r, "  - step: implement\n    id: a\n  - step: implement\n    id: b\n"); werr != nil {
		t.Errorf("distinct ids: %+v", werr)
	}
	if _, werr := ParseWith([]byte(head+"  - step: implement\n"), (*StepLibrary)(nil).lookup()); werr == nil {
		t.Error("reference without a library accepted")
	}
}

func TestLibraryStep_refusals(t *testing.T) {
	cases := map[string]string{
		"skip":        implementLib + "skip: true\n",
		"implementer": "id: r\nname: R\nkind: review\nruns_on: once\ntimeout: 5m\nreview:\n  implementer: a\n",
		"step route":  strings.Replace(implementLib, "    ok: false\n", "    ok: false\n    next: other\n", 1),
	}
	for name, src := range cases {
		if _, _, werr := ParseStep([]byte(src)); werr == nil {
			t.Errorf("%s accepted in a library step", name)
		}
	}
	if _, _, werr := ParseStep([]byte(implementLib)); werr != nil {
		t.Errorf("valid library step: %+v", werr)
	}
}
