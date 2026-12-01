package execcmd

import (
	"go/ast"
	"go/parser"
	"go/token"
	"path/filepath"
	"strconv"
	"strings"
	"testing"
)

func TestRegistryComplete(t *testing.T) {
	for _, e := range Entries() {
		t.Run(e.Binary, func(t *testing.T) {
			if e.Label == "" || len(e.RuleVerbs()) == 0 || GrammarLine(e.Binary) == "" {
				t.Fatalf("label, rule verbs and grammar are required: %+v", e.Label)
			}
			if e.Target != TargetHost && e.Target != TargetName {
				t.Fatalf("unknown target kind %q", e.Target)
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
