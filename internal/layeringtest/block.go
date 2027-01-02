package layeringtest

import (
	"errors"
	"fmt"
	"go/ast"
	"go/parser"
	"go/token"
	"path"
	"path/filepath"
	"regexp"
	"slices"
	"strconv"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/internal/fileservice"
)

// BlockRules describe a block of a module: what it may import, who may import it and which tables
// are its own. Paths are relative to Root and use slashes; a folder is a package.
type BlockRules struct {
	Root, Module string
	// Dirs are walked for Go files.
	Dirs []string
	// Trim is cut off the paths a violation names.
	Trim string
	// Ignore drops a file from every check. Test files are always dropped.
	Ignore  func(file string) bool
	InBlock func(file string) bool
	// Allowed reports a folder a block file may import.
	Allowed func(dir string) bool
	// Helper reports a folder outside the block that may import only helpers.
	Helper func(dir string) bool
	// Mixed reports a folder of several areas, whose files are named one by one.
	Mixed func(dir string) bool
	// Shared reports a file of a mixed folder that both sides use: a block file may use what it
	// declares, and it imports only helpers; nil means none.
	Shared func(file string) bool
	// Typed also type checks Dirs: a block file may use from a mixed folder only what a block
	// file declares, and a file outside the block nothing a block file declares.
	Typed bool
	// BlockDir reports a folder wholly of the block, which a file outside the block may not import;
	// nil leaves the direction from the rest into the block unchecked.
	BlockDir func(dir string) bool
	// Composes reports a file outside the block that may import dir and use what the block declares
	// there; nil means none.
	Composes func(file, dir string) bool
	// Names reports a file outside the block that may import dir for its types and constants only;
	// nil means none.
	Names func(file, dir string) bool
	// Tables maps the Go name of a table's variable in package kiraschema to the table.
	Tables map[string]string
	// BlockTables belong to the block, SplitTables to both sides, every other table to the rest.
	BlockTables, SplitTables []string
	// RustDir is searched for BlockTables; empty for none.
	RustDir string
	// RustExempt are statements of the Rust side that may name a table of the block.
	RustExempt []Exempt
}

// Exempt is the statements of one file that Violations does not read. One the file no longer holds
// is a violation.
type Exempt struct {
	File, Why  string
	Statements []string
}

// Block asserts that rules find no violation.
func Block(t *testing.T, rules BlockRules) {
	t.Helper()
	found, err := Violations(rules)
	if err != nil {
		t.Fatal(err)
	}
	for _, v := range found {
		t.Errorf("violation: %s. The block and the rest reach each other only through the doors", v)
	}
}

// tableUse finds a table named after an SQL keyword.
var tableUse = regexp.MustCompile("\\b(?:FROM|JOIN|INTO|UPDATE|TABLE|REFERENCES)\\s+[\"`]?([a-z][a-z0-9_]*)")

// Violations lists what breaks rules, sorted.
func Violations(r BlockRules) ([]string, error) {
	c := &checker{BlockRules: r, found: map[string]bool{}}
	for _, dir := range r.Dirs {
		if err := c.walk(dir, ".go", c.goFile); err != nil {
			return nil, err
		}
	}
	if c.blockFiles == 0 {
		return nil, errors.New("found no file of the block")
	}
	if r.Typed {
		if err := c.uses(); err != nil {
			return nil, err
		}
	}
	if r.RustDir != "" {
		if err := c.walk(r.RustDir, ".rs", c.rustFile); err != nil {
			return nil, err
		}
	}
	out := make([]string, 0, len(c.found))
	for v := range c.found {
		out = append(out, v)
	}
	slices.Sort(out)
	return out, nil
}

type checker struct {
	BlockRules
	found      map[string]bool
	blockFiles int
}

func (c *checker) add(subject, target string) {
	c.found[strings.TrimPrefix(subject, c.Trim)+" -> "+strings.TrimPrefix(target, c.Trim)] = true
}

func (c *checker) walk(dir, ext string, visit func(file string) error) error {
	root, err := filepath.Abs(filepath.Join(c.Root, dir))
	if err != nil {
		return err
	}
	skip := func(rel string) bool {
		name := path.Base(rel)
		return name == "testdata" || name == "node_modules" || name == "target"
	}
	return fileservice.Host().Walk(root, fileservice.WalkOptions{SkipDir: skip}, func(e fileservice.Entry) error {
		if e.Dir || !strings.HasSuffix(e.Name, ext) || strings.HasSuffix(e.Name, "_test.go") {
			return nil
		}
		return visit(path.Join(filepath.ToSlash(dir), e.Name))
	})
}

// readFile takes a path relative to the working folder too: the host Service wants an absolute one.
func readFile(name string) ([]byte, error) {
	abs, err := filepath.Abs(name)
	if err != nil {
		return nil, err
	}
	return fileservice.Host().ReadFile(abs)
}

func (c *checker) goFile(file string) error {
	if c.Ignore(file) {
		return nil
	}
	f, err := parser.ParseFile(token.NewFileSet(), filepath.Join(c.Root, file), nil, parser.SkipObjectResolution)
	if err != nil {
		return err
	}
	inBlock := c.InBlock(file)
	if inBlock {
		c.blockFiles++
	}
	if err := c.imports(file, f, inBlock); err != nil {
		return err
	}
	return c.data(file, f, inBlock)
}

func (c *checker) imports(file string, f *ast.File, inBlock bool) error {
	dir := path.Dir(file)
	allowed := c.Allowed
	if !inBlock {
		if c.Helper(dir) || c.shared(file) {
			allowed = c.Helper
		} else {
			allowed = func(dep string) bool { return !c.closed(file, dep) }
		}
	}
	subject := dir
	if c.Mixed(dir) {
		subject = file
	}
	for _, spec := range f.Imports {
		full, err := strconv.Unquote(spec.Path.Value)
		if err != nil {
			return err
		}
		if dep, ours := strings.CutPrefix(full, c.Module); ours && dep != dir && !allowed(dep) {
			c.add(subject, dep)
		}
	}
	return nil
}

func (c *checker) shared(file string) bool { return c.Shared != nil && c.Shared(file) }

// closed reports a block folder that file, outside the block, may not import.
func (c *checker) closed(file, dir string) bool {
	return c.BlockDir != nil && c.BlockDir(dir) && !c.composes(file, dir) && !c.names(file, dir)
}

func (c *checker) composes(file, dir string) bool { return c.Composes != nil && c.Composes(file, dir) }

func (c *checker) names(file, dir string) bool { return c.Names != nil && c.Names(file, dir) }

// data reads the tables a file names, through package kiraschema or in an SQL string.
func (c *checker) data(file string, f *ast.File, inBlock bool) error {
	var failed error
	ast.Inspect(f, func(n ast.Node) bool {
		switch x := n.(type) {
		case *ast.SelectorExpr:
			if pkg, ok := x.X.(*ast.Ident); ok && pkg.Name == "kiraschema" {
				if table := c.Tables[x.Sel.Name]; table != "" {
					c.table(file, table, inBlock)
				}
			}
		case *ast.BasicLit:
			if x.Kind != token.STRING {
				return true
			}
			text, err := strconv.Unquote(x.Value)
			if err != nil {
				failed = err
				return false
			}
			for _, m := range tableUse.FindAllStringSubmatch(text, -1) {
				if c.knownTable(m[1]) {
					c.table(file, m[1], inBlock)
				}
			}
		}
		return true
	})
	return failed
}

func (c *checker) knownTable(name string) bool {
	for _, t := range c.Tables {
		if t == name {
			return true
		}
	}
	return false
}

func (c *checker) table(file, table string, inBlock bool) {
	if !slices.Contains(c.SplitTables, table) && slices.Contains(c.BlockTables, table) != inBlock {
		c.add(file, table)
	}
}

func (c *checker) rustFile(file string) error {
	text, err := readFile(filepath.Join(c.Root, file))
	if err != nil {
		return err
	}
	src := string(text)
	for _, e := range c.RustExempt {
		if e.File != file {
			continue
		}
		for _, statement := range e.Statements {
			if !strings.Contains(src, statement) {
				c.add(file, "a stale exemption: "+statement)
			}
			src = strings.ReplaceAll(src, statement, "")
		}
	}
	for _, m := range tableUse.FindAllStringSubmatch(src, -1) {
		if slices.Contains(c.BlockTables, m[1]) {
			c.add(file, m[1])
		}
	}
	return nil
}

// SchemaTables reads the generated file of package kiraschema: each variable's table.
func SchemaTables(file string) (map[string]string, error) {
	f, err := parser.ParseFile(token.NewFileSet(), file, nil, parser.SkipObjectResolution)
	if err != nil {
		return nil, err
	}
	out := map[string]string{}
	for _, decl := range f.Decls {
		g, ok := decl.(*ast.GenDecl)
		if !ok || g.Tok != token.VAR {
			continue
		}
		for _, spec := range g.Specs {
			v := spec.(*ast.ValueSpec)
			lit, ok := v.Values[0].(*ast.CompositeLit)
			if !ok {
				continue
			}
			for _, e := range lit.Elts {
				kv, ok := e.(*ast.KeyValueExpr)
				if !ok {
					continue
				}
				if key, ok := kv.Key.(*ast.Ident); ok && key.Name == "Table" {
					if out[v.Names[0].Name], err = strconv.Unquote(kv.Value.(*ast.BasicLit).Value); err != nil {
						return nil, err
					}
				}
			}
		}
	}
	if len(out) == 0 {
		return nil, fmt.Errorf("%s declares no table", file)
	}
	return out, nil
}
