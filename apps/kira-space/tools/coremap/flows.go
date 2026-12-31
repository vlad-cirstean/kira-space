package main

import (
	"errors"
	"fmt"
	"go/ast"
	"go/parser"
	"go/token"
	"go/types"
	"io/fs"
	"path/filepath"
	"slices"
	"sort"
	"strings"

	"golang.org/x/tools/go/packages"

	"github.com/kirathecat/kira-studio/apps/kira-space/tools/coremap/areas"
	"github.com/kirathecat/kira-studio/apps/kira-space/tools/internal/gotests"
)

const (
	flowsDir    = areas.AppPrefix + "flows"
	harnessPath = areas.ModulePath + areas.AppPrefix + "flowharness"
)

// phaseOfFlows is the chapter's split of the flow tests into rows.
var phaseOfFlows = map[string]string{
	"P1005":       "upgradeflow",
	"P1008+P1009": "adeflow",
	"P1010": "termflow mobileflow agentflow claudeflow harnessflow usageflow journeyflow notifyflow promptflow llmpromptsflow " +
		"appflow captureflow windowflow",
	"P1011": "dbmcpflow",
	"P1012": "dbflow apiflow httpflow grpcflow envflow",
	"P1013": "gitflow repoflow githostflow reviewflow proofflow configflow configsyncflow dockerflow coverage",
}

// blockFlows are the flow packages that only reach the block.
var blockFlows = strings.Fields("dbflow apiflow httpflow grpcflow envflow dbmcpflow")

type flowPackage struct {
	Tests    int            `json:"tests"`
	Uses     int            `json:"uses"`
	Inside   int            `json:"insideUses"`
	ByInside map[string]int `json:"insideByName"`
	Options  map[string]int `json:"options"`
}

type flowReport struct {
	Tests       int                     `json:"tests"`
	Packages    int                     `json:"packages"`
	BlockTests  int                     `json:"blockTests"`
	Files       int                     `json:"files"`
	InsideFiles int                     `json:"insideFiles"`
	InsideTests int                     `json:"insideTests"`
	Uses        int                     `json:"uses"`
	Inside      int                     `json:"insideUses"`
	OptionUses  int                     `json:"optionUses"`
	Options     map[string]int          `json:"options"`
	Phases      map[string]int          `json:"testsByPhase"`
	ByPackage   map[string]*flowPackage `json:"byPackage"`
}

func (r *flowReport) pkg(file string) *flowPackage {
	name := filepath.Base(filepath.Dir(file))
	if r.ByPackage[name] == nil {
		r.ByPackage[name] = &flowPackage{ByInside: map[string]int{}, Options: map[string]int{}}
	}
	return r.ByPackage[name]
}

// flows counts the flow tests and what they reach of the backend. Bound methods are the app's own
// calls; every other use of the harness's W field reaches inside.
func flows(root string, services []service) (*flowReport, error) {
	r := &flowReport{Options: map[string]int{}, Phases: map[string]int{}, ByPackage: map[string]*flowPackage{}}
	files, err := flowFiles(root)
	if err != nil {
		return nil, err
	}
	r.Files = len(files)
	wire := map[string][]string{}
	for _, s := range services {
		wire[s.Field] = s.Methods
	}
	inside := map[string][]token.Pos{}
	if err := r.typedUses(root, wire, inside); err != nil {
		return nil, err
	}
	fset := token.NewFileSet()
	for _, file := range files {
		f, err := parser.ParseFile(fset, file, nil, 0)
		if err != nil {
			return nil, err
		}
		r.countTests(fset, f, file, inside[file])
	}
	r.Packages = len(r.ByPackage)
	return r, r.totals()
}

func flowFiles(root string) ([]string, error) {
	var out []string
	err := filepath.WalkDir(filepath.Join(root, flowsDir), func(p string, d fs.DirEntry, err error) error {
		if err == nil && !d.IsDir() && strings.HasSuffix(p, "_test.go") {
			out = append(out, p)
		}
		return err
	})
	return out, err
}

// typedUses type checks the flow tests and records every use of App.W and every harness option.
// inside gets, per file, the positions of the uses that are no bound method.
func (r *flowReport) typedUses(root string, wire map[string][]string, inside map[string][]token.Pos) error {
	cfg := &packages.Config{Dir: root, Mode: packages.LoadSyntax, Tests: true}
	pkgs, err := packages.Load(cfg, "./"+flowsDir+"/...")
	if err != nil {
		return err
	}
	if packages.PrintErrors(pkgs) > 0 {
		return errors.New("the flow tests do not type check")
	}
	seen := map[string]bool{}
	for _, p := range pkgs {
		for _, f := range p.Syntax {
			file := p.Fset.Position(f.Pos()).Filename
			// The offsets of this load and of the syntax-only parse below are the same bytes.
			if !strings.HasSuffix(file, "_test.go") || seen[file] {
				continue
			}
			seen[file] = true
			r.walkTyped(p, f, file, wire, inside)
		}
	}
	return nil
}

func (r *flowReport) walkTyped(p *packages.Package, f *ast.File, file string, wire map[string][]string, inside map[string][]token.Pos) {
	var stack []ast.Node
	ast.Inspect(f, func(n ast.Node) bool {
		if n == nil {
			stack = stack[:len(stack)-1]
			return true
		}
		stack = append(stack, n)
		switch x := n.(type) {
		case *ast.Ident:
			// Package level only: a func, or an alias variable of one in another package.
			if o := p.TypesInfo.Uses[x]; o != nil && o.Pkg() != nil && o.Pkg().Path() == harnessPath &&
				o.Parent() == o.Pkg().Scope() && strings.HasPrefix(o.Name(), "With") {
				r.pkg(file).Options[o.Name()]++
			}
		case *ast.SelectorExpr:
			if !isWiredField(p.TypesInfo, x) {
				return true
			}
			name, onWire := classify(stack, wire)
			pk := r.pkg(file)
			pk.Uses++
			if !onWire {
				pk.Inside++
				pk.ByInside[name]++
				inside[file] = append(inside[file], token.Pos(p.Fset.Position(x.Pos()).Offset))
			}
		}
		return true
	})
}

// isWiredField reports whether sel is the W field of the in-process harness.
func isWiredField(info *types.Info, sel *ast.SelectorExpr) bool {
	s := info.Selections[sel]
	if s == nil || s.Kind() != types.FieldVal || s.Obj().Name() != "W" {
		return false
	}
	v, ok := s.Obj().(*types.Var)
	return ok && v.Pkg() != nil && v.Pkg().Path() == harnessPath
}

// classify names what follows the W selector at the top of the stack, and says whether it is a
// bound method. A service passed on as a whole has no method name and counts as inside.
func classify(stack []ast.Node, wire map[string][]string) (string, bool) {
	names := [2]string{}
	node := stack[len(stack)-1]
	for i, j := len(stack)-2, 0; i >= 0 && j < 2; i-- {
		if p, ok := stack[i].(*ast.ParenExpr); ok {
			node = p
			continue
		}
		sel, ok := stack[i].(*ast.SelectorExpr)
		if !ok || sel.X != node {
			break
		}
		names[j], node = sel.Sel.Name, sel
		j++
	}
	methods, bound := wire[names[0]]
	return names[0] + "." + names[1], bound && slices.Contains(methods, names[1])
}

func (r *flowReport) countTests(fset *token.FileSet, f *ast.File, file string, inside []token.Pos) {
	pk := r.pkg(file)
	if len(inside) > 0 {
		r.InsideFiles++
	}
	for _, decl := range f.Decls {
		fn, ok := decl.(*ast.FuncDecl)
		if !ok || !gotests.IsTest(fn) {
			continue
		}
		pk.Tests++
		from, to := fset.Position(fn.Pos()).Offset, fset.Position(fn.End()).Offset
		if slices.ContainsFunc(inside, func(p token.Pos) bool { return int(p) >= from && int(p) < to }) {
			r.InsideTests++
		}
	}
}

func (r *flowReport) totals() error {
	phase := map[string]string{}
	for p, list := range phaseOfFlows {
		for _, name := range strings.Fields(list) {
			phase[name] = p
		}
	}
	var unknown []string
	for name, p := range r.ByPackage {
		r.Tests += p.Tests
		r.Uses += p.Uses
		r.Inside += p.Inside
		if slices.Contains(blockFlows, name) {
			r.BlockTests += p.Tests
		}
		for opt, n := range p.Options {
			r.Options[opt] += n
			r.OptionUses += n
		}
		if phase[name] == "" {
			unknown = append(unknown, name)
			continue
		}
		r.Phases[phase[name]] += p.Tests
	}
	if len(unknown) > 0 {
		sort.Strings(unknown)
		return fmt.Errorf("flow packages in no phase (add to phaseOfFlows): %s", strings.Join(unknown, ", "))
	}
	return nil
}
