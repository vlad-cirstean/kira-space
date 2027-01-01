package main

import (
	"go/ast"
	"go/parser"
	"go/token"
	"go/types"
	"slices"
	"sort"
	"strings"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/tools/internal/gotests"
)

// facts is what one test checks, its helpers included.
type facts struct {
	messages, contracts, subtests map[string]int
	unnamed, skips                int
	waits                         []time.Duration
	constraint                    string
}

// pkgIndex holds the declarations of one test package.
type pkgIndex struct {
	funcs, methods map[string][]*ast.FuncDecl
	// shared are the harness methods tests call as app.Name.
	shared       map[string]*ast.FuncDecl
	consts       map[string]ast.Expr
	imports      map[string]bool
	testingNames map[string]bool
	constraints  map[*ast.FuncDecl]string
	tests        []*ast.FuncDecl
	asserts      map[*ast.FuncDecl]bool
}

// testsOf gives the facts of every test of one package, by test name. shared is the source of the
// helpers the packages share, or nil.
func testsOf(files sources, shared []byte) (map[string]*facts, error) {
	p := &pkgIndex{
		funcs: map[string][]*ast.FuncDecl{}, methods: map[string][]*ast.FuncDecl{}, consts: map[string]ast.Expr{},
		imports: map[string]bool{}, testingNames: map[string]bool{"t": true, "tb": true}, constraints: map[*ast.FuncDecl]string{},
		asserts: map[*ast.FuncDecl]bool{}, shared: map[string]*ast.FuncDecl{},
	}
	names := make([]string, 0, len(files))
	for name := range files {
		names = append(names, name)
	}
	sort.Strings(names)
	fset := token.NewFileSet()
	for _, name := range names {
		f, err := parser.ParseFile(fset, name, files[name], parser.ParseComments|parser.SkipObjectResolution)
		if err != nil {
			return nil, err
		}
		p.add(f)
	}
	if shared != nil {
		f, err := parser.ParseFile(fset, sharedHelpers, shared, parser.SkipObjectResolution)
		if err != nil {
			return nil, err
		}
		p.addShared(f)
	}
	p.markAsserting()
	out := map[string]*facts{}
	for _, t := range p.tests {
		out[t.Name.Name] = p.factsOf(t)
	}
	return out, nil
}

func (p *pkgIndex) add(f *ast.File) {
	for _, imp := range f.Imports {
		path, _ := literal(imp.Path)
		name := path[strings.LastIndex(path, "/")+1:]
		if imp.Name != nil {
			name = imp.Name.Name
		}
		p.imports[name] = true
	}
	constraint := buildConstraint(f)
	for _, decl := range f.Decls {
		switch d := decl.(type) {
		case *ast.GenDecl:
			p.addConsts(d)
		case *ast.FuncDecl:
			if d.Body == nil {
				continue
			}
			if d.Recv != nil {
				p.methods[d.Name.Name] = append(p.methods[d.Name.Name], d)
			} else {
				p.funcs[d.Name.Name] = append(p.funcs[d.Name.Name], d)
			}
			p.addTestingNames(d)
			if gotests.IsTest(d) {
				p.tests = append(p.tests, d)
				p.constraints[d] = constraint
			}
		}
	}
}

// addShared records the methods of the shared helpers; their imports stay out of the package's.
func (p *pkgIndex) addShared(f *ast.File) {
	for _, decl := range f.Decls {
		if d, ok := decl.(*ast.FuncDecl); ok && d.Recv != nil && d.Body != nil {
			p.shared[d.Name.Name] = d
			p.addTestingNames(d)
		}
	}
}

// onApp reports a receiver that is the harness app, not one of its service clients.
func onApp(e ast.Expr) bool {
	s := types.ExprString(e)
	return s == "app" || strings.HasSuffix(s, ".app")
}

func buildConstraint(f *ast.File) string {
	for _, group := range f.Comments {
		if group.Pos() > f.Package {
			break
		}
		for _, c := range group.List {
			if strings.HasPrefix(c.Text, "//go:build ") {
				return c.Text
			}
		}
	}
	return ""
}

func (p *pkgIndex) addConsts(d *ast.GenDecl) {
	for _, spec := range d.Specs {
		if v, ok := spec.(*ast.ValueSpec); ok && len(v.Values) == len(v.Names) {
			for i, n := range v.Names {
				p.consts[n.Name] = v.Values[i]
			}
		}
	}
}

// addTestingNames records the names the package gives its *testing.T and testing.TB parameters.
func (p *pkgIndex) addTestingNames(d *ast.FuncDecl) {
	ast.Inspect(d, func(n ast.Node) bool {
		if ft, ok := n.(*ast.FuncType); ok && ft.Params != nil {
			for _, field := range ft.Params.List {
				switch types.ExprString(field.Type) {
				case "*testing.T", "testing.TB":
					for _, name := range field.Names {
						p.testingNames[name.Name] = true
					}
				}
			}
		}
		return true
	})
}

func (p *pkgIndex) isTesting(e ast.Expr) bool {
	switch x := e.(type) {
	case *ast.Ident:
		return p.testingNames[x.Name]
	case *ast.SelectorExpr:
		return x.Sel.Name == "t" || x.Sel.Name == "T"
	}
	return false
}

// helpersAt returns the declarations of the package a call or a function value may stand for.
func (p *pkgIndex) helpersAt(e ast.Expr) []*ast.FuncDecl {
	switch x := e.(type) {
	case *ast.Ident:
		return p.funcs[x.Name]
	case *ast.SelectorExpr:
		if d := p.shared[x.Sel.Name]; d != nil && onApp(x.X) {
			return []*ast.FuncDecl{d}
		}
		if id, ok := x.X.(*ast.Ident); ok && p.imports[id.Name] {
			return nil
		}
		return p.methods[x.Sel.Name]
	}
	return nil
}

// references are the helpers one node calls or passes on; calls tells a call from a value.
func (p *pkgIndex) references(n ast.Node, visit func(helpers []*ast.FuncDecl)) {
	values := func(list []ast.Expr) {
		for _, a := range list {
			if h := p.helpersAt(a); h != nil {
				visit(h)
			}
		}
	}
	switch x := n.(type) {
	case *ast.CallExpr:
		if h := p.helpersAt(x.Fun); h != nil {
			visit(h)
		}
		values(x.Args)
	case *ast.CompositeLit:
		values(x.Elts)
	case *ast.KeyValueExpr:
		values([]ast.Expr{x.Value})
	case *ast.AssignStmt:
		values(x.Rhs)
	}
}

// markAsserting finds the functions that check something, directly or through a helper.
func (p *pkgIndex) markAsserting() {
	var all []*ast.FuncDecl
	for _, d := range p.shared {
		all = append(all, d)
	}
	for _, group := range []map[string][]*ast.FuncDecl{p.funcs, p.methods} {
		for _, decls := range group {
			all = append(all, decls...)
		}
	}
	for changed := true; changed; {
		changed = false
		for _, d := range all {
			if p.asserts[d] {
				continue
			}
			ast.Inspect(d.Body, func(n ast.Node) bool {
				if call, ok := n.(*ast.CallExpr); ok && p.isCheck(call) {
					p.asserts[d] = true
				}
				p.references(n, func(helpers []*ast.FuncDecl) {
					if slices.ContainsFunc(helpers, func(h *ast.FuncDecl) bool { return p.asserts[h] }) {
						p.asserts[d] = true
					}
				})
				return !p.asserts[d]
			})
			changed = changed || p.asserts[d]
		}
	}
}

func (p *pkgIndex) isCheck(call *ast.CallExpr) bool {
	sel, ok := call.Fun.(*ast.SelectorExpr)
	if !ok {
		return false
	}
	switch sel.Sel.Name {
	case "Error", "Errorf", "Fatal", "Fatalf", "Fail", "FailNow":
		return p.isTesting(sel.X)
	case "Contract", "ContractEvent":
		return true
	}
	return isHarnessWait(sel)
}

// isHarnessWait reports the waits that fail the test themselves: testx.Wait* and the event waits.
func isHarnessWait(sel *ast.SelectorExpr) bool {
	on := types.ExprString(sel.X)
	if on == "testx" {
		return strings.HasPrefix(sel.Sel.Name, "Wait")
	}
	return strings.HasSuffix(on, ".Events") && (sel.Sel.Name == "Wait" || sel.Sel.Name == "WaitAfter")
}

func (p *pkgIndex) factsOf(test *ast.FuncDecl) *facts {
	f := &facts{messages: map[string]int{}, contracts: map[string]int{}, subtests: map[string]int{}, constraint: p.constraints[test]}
	seen := map[*ast.FuncDecl]bool{test: true}
	todo := []*ast.FuncDecl{test}
	for len(todo) > 0 {
		d := todo[0]
		todo = todo[1:]
		ast.Inspect(d.Body, func(n ast.Node) bool {
			if call, ok := n.(*ast.CallExpr); ok {
				p.record(f, call)
			}
			p.references(n, func(helpers []*ast.FuncDecl) {
				// Every call site of a checking helper is one check of its own: dropping one of
				// several calls must show.
				if slices.ContainsFunc(helpers, func(h *ast.FuncDecl) bool { return p.asserts[h] }) {
					f.unnamed++
				}
				for _, h := range helpers {
					if !seen[h] {
						seen[h] = true
						todo = append(todo, h)
					}
				}
			})
			return true
		})
	}
	slices.Sort(f.waits)
	return f
}

func (p *pkgIndex) record(f *facts, call *ast.CallExpr) {
	p.recordWaits(f, call)
	sel, ok := call.Fun.(*ast.SelectorExpr)
	if !ok {
		return
	}
	name, on := sel.Sel.Name, types.ExprString(sel.X)
	switch {
	case p.isTesting(sel.X):
		p.recordOnT(f, call, name)
	case name == "Contract" || name == "ContractEvent":
		recordContract(f, call, on, name)
	case isHarnessWait(sel):
		f.unnamed++
	case on == "testx" && strings.HasPrefix(name, "Skip"), name == "Complete" && isHarness(on):
		f.skips++
	}
}

// isHarness reports the packages whose Complete skips a test outside the complete suite.
func isHarness(on string) bool {
	return on == "flowtest" || on == "flowharness" || on == "wireapp"
}

func (p *pkgIndex) recordOnT(f *facts, call *ast.CallExpr, name string) {
	switch name {
	case "Error", "Errorf", "Fatal", "Fatalf":
		if len(call.Args) > 0 {
			if msg, ok := literal(call.Args[0]); ok && hasLetter(msg) {
				f.messages[msg]++
				return
			}
		}
		f.unnamed++
	case "Fail", "FailNow":
		f.unnamed++
	case "Skip", "Skipf", "SkipNow":
		f.skips++
	case "Run":
		if len(call.Args) > 0 {
			if s, ok := literal(call.Args[0]); ok {
				f.subtests[s]++
			}
		}
	}
}

// recordContract keys a recorded value by scenario and key: flowtest.Contract(t, dir, scenario,
// key), app.Contract(t, scenario, key) and app.ContractEvent(t, scenario, event).
func recordContract(f *facts, call *ast.CallExpr, on, name string) {
	at := 1
	if on == "flowtest" {
		at = 2
	}
	if len(call.Args) <= at {
		return
	}
	key := "event"
	if name == "Contract" && len(call.Args) > at+1 {
		key = named(call.Args[at+1])
	}
	f.contracts[named(call.Args[at])+" "+key]++
}

// recordWaits takes the time limits of a call that waits: a harness wait, a helper named wait*, a
// deadline, or any helper of the package that is handed one.
func (p *pkgIndex) recordWaits(f *facts, call *ast.CallExpr) {
	waits := p.helpersAt(call.Fun) != nil
	switch fun := call.Fun.(type) {
	case *ast.Ident:
		waits = waits || strings.HasPrefix(strings.ToLower(fun.Name), "wait")
	case *ast.SelectorExpr:
		on, name := types.ExprString(fun.X), fun.Sel.Name
		waits = waits || isHarnessWait(fun) || strings.HasPrefix(strings.ToLower(name), "wait") ||
			(on == "time" && name == "After") || (on == "time.Now()" && name == "Add") ||
			(on == "context" && (name == "WithTimeout" || name == "WithDeadline"))
	}
	if !waits {
		return
	}
	for _, a := range call.Args {
		if d, unit, ok := duration(a, p.consts, 0); ok && unit && d > 0 {
			f.waits = append(f.waits, d)
		}
	}
}
