package execcmd

import (
	"errors"
	"go/ast"
	"go/parser"
	"go/token"
	"path/filepath"
	"regexp"
	"slices"
	"strconv"
	"strings"
	"testing"
	"unicode/utf8"
)

var reCredName = regexp.MustCompile(`(?i)TOKEN|SECRET|PASSWORD|KEY|AUTH|CRED`)

func TestRegistryComplete(t *testing.T) {
	for _, e := range Entries() {
		t.Run(e.Binary, func(t *testing.T) {
			if e.Label == "" || len(e.RuleVerbs()) == 0 || GrammarLine(e.Binary) == "" {
				t.Fatalf("label, rule verbs and grammar are required: %+v", e.Label)
			}
			if e.Target != TargetHost && e.Target != TargetName {
				t.Fatalf("unknown target kind %q", e.Target)
			}
			if e.TargetLabel == "" {
				t.Fatal("TargetLabel is required")
			}
			for _, n := range e.PassEnv {
				if reCredName.MatchString(n) {
					t.Fatalf("PassEnv %s looks like a credential", n)
				}
			}
			for _, kv := range e.SetEnv {
				if k, _, ok := strings.Cut(kv, "="); !ok || k == "" {
					t.Fatalf("SetEnv %q is not KEY=VALUE", kv)
				}
			}
			if !e.Defaults.Valid() {
				t.Fatalf("invalid defaults %+v", e.Defaults)
			}
			if e.Builtin {
				return
			}
			if len(e.VersionArgs) == 0 || !strings.HasPrefix(e.Setup.DocsURL, "https://") {
				t.Fatal("non-builtin needs VersionArgs and an https DocsURL")
			}
			for _, os := range []string{"darwin", "linux", "windows"} {
				found := false
				for _, s := range e.Setup.Steps {
					if s.Purpose == "install" && s.OS == os {
						found = true
					}
				}
				if !found {
					t.Errorf("no install step for %s", os)
				}
			}
		})
	}
}

// A renderer table without a registry entry must fail: every package-level Renderer var is registered.
func TestEveryRendererRegistered(t *testing.T) {
	files, err := filepath.Glob("*.go")
	if err != nil {
		t.Fatal(err)
	}
	fset := token.NewFileSet()
	found := 0
	for _, f := range files {
		if strings.HasSuffix(f, "_test.go") {
			continue
		}
		file, err := parser.ParseFile(fset, f, nil, 0)
		if err != nil {
			t.Fatal(err)
		}
		for _, d := range file.Decls {
			gd, ok := d.(*ast.GenDecl)
			if !ok || gd.Tok != token.VAR {
				continue
			}
			for _, sp := range gd.Specs {
				vs := sp.(*ast.ValueSpec)
				for _, v := range vs.Values {
					lit, ok := v.(*ast.CompositeLit)
					if !ok {
						continue
					}
					if id, ok := lit.Type.(*ast.Ident); !ok || id.Name != "Renderer" {
						continue
					}
					found++
					bin := rendererBinary(lit)
					if _, ok := Lookup(bin); !ok {
						t.Errorf("%s: renderer %q has no Register(Entry{...})", f, bin)
					}
				}
			}
		}
	}
	if found == 0 {
		t.Fatal("guard found no Renderer vars")
	}
}

func rendererBinary(lit *ast.CompositeLit) string {
	for _, el := range lit.Elts {
		kv, ok := el.(*ast.KeyValueExpr)
		if !ok {
			continue
		}
		if k, ok := kv.Key.(*ast.Ident); ok && k.Name == "Binary" {
			if bl, ok := kv.Value.(*ast.BasicLit); ok {
				s, _ := strconv.Unquote(bl.Value)
				return s
			}
		}
	}
	return ""
}

// verbKeys lists the verb keys ("run", "pr merge") of a renderer.
func verbKeys(r Renderer) map[string]bool {
	keys := map[string]bool{}
	for _, v := range r.Verbs {
		for _, n := range v.Names {
			if len(v.Subs) == 0 {
				keys[n] = true
			}
			for _, s := range v.Subs {
				keys[n+" "+s] = true
			}
		}
	}
	return keys
}

func TestNotesNameFlags(t *testing.T) {
	for _, e := range Entries() {
		r := e.Renderer
		keys := verbKeys(r)
		for _, n := range r.Notes {
			f, ok := r.flag(n.Long)
			if !ok && r.Binary != "git" {
				t.Errorf("%s note names unknown flag %q", r.Binary, n.Long)
			}
			if n.Text == "" && n.Tone == "" {
				t.Errorf("%s note on %q has neither text nor tone", r.Binary, n.Long)
			}
			ids := []string{fieldID(f)}
			if r.Binary == "git" {
				ids = nil
				for _, v := range append([]string{""}, n.Verbs...) {
					ids = append(ids, gitFieldID(v, n.Long))
				}
			}
			for _, id := range ids {
				if label := fieldLabel(id); strings.Contains(strings.ToLower(n.Text), strings.ToLower(label)) {
					t.Errorf("%s note on %q repeats its label %q: %q", r.Binary, n.Long, label, n.Text)
				}
			}
			for _, v := range n.Verbs {
				if !keys[v] {
					t.Errorf("%s note on %q names unknown verb %q", r.Binary, n.Long, v)
				}
			}
		}
		for _, n := range r.OutsideNotes {
			for _, v := range n.Verbs {
				if !keys[v] {
					t.Errorf("%s outside note on %q names unknown verb %q", r.Binary, n.Long, v)
				}
			}
		}
	}
}

// Need groups name flags the verb allows.
func TestNeedGroupsAllowed(t *testing.T) {
	for _, e := range Entries() {
		for _, v := range e.Renderer.Verbs {
			for _, group := range v.Need {
				for _, long := range group {
					if _, ok := e.Renderer.flag(long); !ok || !slices.Contains(v.Flags, long) {
						t.Errorf("%s %v: need %q is not an allowed flag", e.Binary, v.Names, long)
					}
				}
			}
		}
	}
}

// Every field id any table emits has a label and a rank, and every label names an id some table can emit.
func TestFieldLabels(t *testing.T) {
	for _, e := range Entries() {
		for _, f := range e.Renderer.Flags {
			if f.Field == FieldNone {
				continue
			}
			if f.Rank.index() < RankSubject.index() {
				t.Errorf("%s --%s: no rank", e.Binary, f.Long)
			}
		}
	}
	for key, tbl := range gitVerbFlags {
		for _, g := range tbl.groups {
			if gitRank(key, g.canon) == "" {
				t.Errorf("git %s --%s: no rank in gitRanks", key, g.canon)
			}
		}
	}
	for k := range gitFieldIDs {
		if verb, canon, ok := strings.Cut(k, ":"); ok && gitRank(verb, canon) == "" {
			t.Errorf("git %s: no rank in gitRanks", k)
		}
	}

	ids := FieldIDs()
	for _, id := range ids {
		if fieldLabels[id] == "" {
			t.Errorf("field %q has no label", id)
		}
	}
	for id := range fieldLabels {
		if !slices.Contains(ids, id) {
			t.Errorf("label %q names no field any table emits", id)
		}
	}
}

// Pos covers every verb with positional text, verbs of one name share it, and Choice marks only boolean flags
// that fill a shared field.
func TestVerbPos(t *testing.T) {
	for _, e := range Entries() {
		r := e.Renderer
		for i, v := range r.Verbs {
			if v.Args != "" && len(v.Pos) == 0 {
				t.Errorf("%s %v: Args %q without Pos", e.Binary, v.Names, v.Args)
			}
			for _, w := range r.Verbs[i+1:] {
				if slices.Equal(v.Names, w.Names) && slices.Equal(v.Subs, w.Subs) && !slices.Equal(v.Pos, w.Pos) {
					t.Errorf("%s %v %v: entries disagree on Pos: %v vs %v", e.Binary, v.Names, v.Subs, v.Pos, w.Pos)
				}
			}
		}
		for _, f := range r.Flags {
			if f.Choice && (!f.isBool() || f.Field == "") {
				t.Errorf("%s --%s: Choice needs a boolean flag with a Field", e.Binary, f.Long)
			}
		}
	}
}

// A refusal that knows its verb quotes that verb's grammar part, which stays a piece of the binary's line.
func TestRefusalQuotesVerbForm(t *testing.T) {
	_, err := classify(t, "kubectl --context dev scale deployment/api", t.TempDir())
	var r *Refusal
	if !errors.As(err, &r) {
		t.Fatalf("want a refusal, got %v", err)
	}
	const want = "kubectl --context CTX [-n NS] scale KIND/NAME --replicas N [--dry-run client|server]"
	if r.Form != want {
		t.Fatalf("Form = %q, want %q", r.Form, want)
	}
	if !strings.Contains(GrammarLine("kubectl"), strings.TrimPrefix(want, "kubectl --context CTX [-n NS] ")) {
		t.Fatalf("the verb part drifted from the grammar line")
	}
}

// grammarBudget caps the generated grammar the agent loads with the exec tool, in runes. Raise it only with
// a reason in the commit message. P798: notes deduped, 5540 to 5468.
const grammarBudget = 5468

func TestGrammarBudget(t *testing.T) {
	if n := utf8.RuneCountInString(Grammar()); n > grammarBudget {
		t.Fatalf("grammar is %d runes, over the %d budget", n, grammarBudget)
	}
	t.Logf("grammar: %d runes", utf8.RuneCountInString(Grammar()))
}

// A note rides on the value of the field its flag fills: a flag with no field would drop the note from the card.
func TestNotesHaveField(t *testing.T) {
	for _, e := range Entries() {
		r := e.Renderer
		for _, n := range r.Notes {
			var ids []string
			if f, ok := r.flag(n.Long); ok {
				ids = append(ids, fieldID(f))
			}
			if r.Binary == "git" {
				ids = nil
				for _, v := range append([]string{""}, n.Verbs...) {
					ids = append(ids, gitFieldID(v, n.Long))
				}
			}
			if len(ids) == 0 {
				t.Errorf("%s note on %q has no field", r.Binary, n.Long)
			}
			for _, id := range ids {
				if id == FieldNone || id == "" {
					t.Errorf("%s note on %q fills no field: the card would drop it", r.Binary, n.Long)
				}
			}
		}
	}
}
