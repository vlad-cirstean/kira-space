// Command checkprompts fails on an MCP text in Go that bypasses the block's registry
// (internal/llmprompts); run from the repo root. The rules over the texts themselves are
// scripts/checks/prompts.ts.
package main

import (
	"fmt"
	"go/ast"
	"go/parser"
	"go/token"
	"io/fs"
	"os"
	"path/filepath"
	"sort"
	"strings"
)

// literalFields lists the composite literals whose text fields must come from the registry.
var literalFields = map[string][]string{
	"mcp.Tool":           {"Description"},
	"mcp.Prompt":         {"Description"},
	"mcp.PromptArgument": {"Description"},
	"mcp.ServerOptions":  {"Instructions"},
}

var skipDirs = map[string]bool{
	".git": true, "node_modules": true, "dist": true, "bindings": true, ".codegraph": true,
	"testdata": true, "docs": true, "tests": true, "testing": true, "test-results": true, ".claude": true,
}

func main() {
	root := "."
	if len(os.Args) > 1 {
		root = os.Args[1]
	}
	var problems []string
	err := filepath.WalkDir(root, func(path string, d fs.DirEntry, err error) error {
		if err != nil {
			return err
		}
		rel, _ := filepath.Rel(root, path)
		rel = filepath.ToSlash(rel)
		if d.IsDir() {
			if skipDirs[d.Name()] || rel == "internal/llmprompts" || rel == "internal/flowtest" {
				return filepath.SkipDir
			}
			return nil
		}
		if !strings.HasSuffix(path, ".go") || strings.HasSuffix(path, "_test.go") {
			return nil
		}
		raw, err := os.ReadFile(path)
		if err != nil {
			return err
		}
		problems = append(problems, goProblems(rel, raw)...)
		return nil
	})
	if err != nil {
		fmt.Fprintln(os.Stderr, "checkprompts:", err)
		os.Exit(2)
	}
	if len(problems) > 0 {
		sort.Strings(problems)
		fmt.Fprintln(os.Stderr, strings.Join(problems, "\n"))
		fmt.Fprintf(os.Stderr, "checkprompts: %d problem(s): move prompts into a registry\n", len(problems))
		os.Exit(1)
	}
	fmt.Println("checkprompts: every MCP text in Go comes from the registry.")
}

func goProblems(rel string, src []byte) []string {
	fset := token.NewFileSet()
	f, err := parser.ParseFile(fset, rel, src, 0)
	if err != nil {
		return []string{fmt.Sprintf("%s: %v", rel, err)}
	}
	var out []string
	at := func(p token.Pos, msg string) {
		out = append(out, fmt.Sprintf("%s:%d: %s", rel, fset.Position(p).Line, msg))
	}
	ast.Inspect(f, func(n ast.Node) bool {
		switch x := n.(type) {
		case *ast.Field:
			if x.Tag != nil && strings.Contains(x.Tag.Value, `jsonschema:"`) {
				at(x.Tag.Pos(), "jsonschema tag: describe the argument in the registry (llmprompts.InputSchema)")
			}
		case *ast.CompositeLit:
			fields := literalFields[typeName(x.Type)]
			for _, e := range x.Elts {
				kv, ok := e.(*ast.KeyValueExpr)
				if !ok {
					continue
				}
				key, ok := kv.Key.(*ast.Ident)
				if !ok || !contains(fields, key.Name) {
					continue
				}
				if !usesRegistry(kv.Value) {
					at(kv.Pos(), fmt.Sprintf("%s.%s is not an llmprompts call", typeName(x.Type), key.Name))
				}
			}
		}
		return true
	})
	return out
}

func typeName(e ast.Expr) string {
	if sel, ok := e.(*ast.SelectorExpr); ok {
		if id, ok := sel.X.(*ast.Ident); ok {
			return id.Name + "." + sel.Sel.Name
		}
	}
	return ""
}

func contains(list []string, s string) bool {
	for _, x := range list {
		if x == s {
			return true
		}
	}
	return false
}

func usesRegistry(e ast.Expr) bool {
	found := false
	ast.Inspect(e, func(n ast.Node) bool {
		if id, ok := n.(*ast.Ident); ok && id.Name == "llmprompts" {
			found = true
		}
		return !found
	})
	return found
}
