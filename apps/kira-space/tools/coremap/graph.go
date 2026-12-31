package main

import (
	"errors"
	"go/types"
	"path"
	"slices"
	"strings"

	"golang.org/x/tools/go/callgraph"
	"golang.org/x/tools/go/callgraph/cha"
	"golang.org/x/tools/go/callgraph/vta"
	"golang.org/x/tools/go/packages"
	"golang.org/x/tools/go/ssa"
	"golang.org/x/tools/go/ssa/ssautil"

	"github.com/kirathecat/kira-studio/apps/kira-space/tools/coremap/areas"
)

// ref is a use of a symbol of another package of the module.
type ref struct {
	From, FromFile, To, ToFile, Name, Kind string
}

// edge is a possible call between two functions of the module.
type edge struct {
	FromFile, ToFn, ToFile, Mode, Iface string
}

// extCall is a call into the standard library or a dependency.
type extCall struct{ FromFile, To, ToFn string }

type graph struct {
	root  string
	pkgs  []*packages.Package
	refs  []ref
	edges []edge
	ext   []extCall
}

// loadGraph type checks the two programs and builds their call graph.
func loadGraph(root string) (*graph, error) {
	cfg := &packages.Config{Dir: root, Mode: packages.LoadAllSyntax}
	pkgs, err := packages.Load(cfg, "./apps/kira-space/cmd/kira-backend", "./apps/kira-space/cmd/kira-runner")
	if err != nil {
		return nil, err
	}
	if packages.PrintErrors(pkgs) > 0 {
		return nil, errors.New("the programs do not type check")
	}
	g := &graph{root: root, pkgs: pkgs}
	g.collectRefs()
	g.collectCalls()
	return g, nil
}

func (g *graph) collectRefs() {
	seen := map[ref]bool{}
	packages.Visit(g.pkgs, nil, func(p *packages.Package) {
		if !strings.HasPrefix(p.PkgPath, areas.ModulePath) {
			return
		}
		for id, o := range p.TypesInfo.Uses {
			if o == nil || o.Pkg() == nil || o.Pkg().Path() == p.PkgPath || !strings.HasPrefix(o.Pkg().Path(), areas.ModulePath) {
				continue
			}
			kind, name := describe(o)
			if kind == "" {
				continue
			}
			seen[ref{
				From: p.PkgPath, FromFile: relTo(g.root, p.Fset.Position(id.Pos()).Filename),
				To: o.Pkg().Path(), ToFile: relTo(g.root, p.Fset.Position(o.Pos()).Filename), Name: name, Kind: kind,
			}] = true
		}
	})
	for r := range seen {
		g.refs = append(g.refs, r)
	}
}

func describe(o types.Object) (kind, name string) {
	switch x := o.(type) {
	case *types.Func:
		return describeFunc(x)
	case *types.TypeName:
		if _, ok := x.Type().Underlying().(*types.Interface); ok {
			return "iface", o.Name()
		}
		return "type", o.Name()
	case *types.Const:
		return "const", o.Name()
	case *types.Var:
		if x.IsField() {
			return "field", o.Name()
		}
		return "var", o.Name()
	}
	return "", ""
}

func describeFunc(f *types.Func) (kind, name string) {
	recv := f.Signature().Recv()
	if recv == nil {
		return "func", f.Name()
	}
	t := recv.Type()
	if p, ok := t.(*types.Pointer); ok {
		t = p.Elem()
	}
	n, ok := t.(*types.Named)
	if !ok {
		return "method", f.Name()
	}
	if _, ok := n.Underlying().(*types.Interface); ok {
		return "ifacemethod", n.Obj().Name() + "." + f.Name()
	}
	return "method", n.Obj().Name() + "." + f.Name()
}

func (g *graph) collectCalls() {
	prog, _ := ssautil.AllPackages(g.pkgs, ssa.InstantiateGenerics)
	prog.Build()
	fns := ssautil.AllFunctions(prog)
	seen := map[edge]bool{}
	_ = callgraph.GraphVisitEdges(vta.CallGraph(fns, cha.CallGraph(prog)), func(e *callgraph.Edge) error {
		g.addEdge(prog, seen, e)
		return nil
	})
	for e := range seen {
		g.edges = append(g.edges, e)
	}
	ext := map[extCall]bool{}
	for f := range fns {
		if strings.HasPrefix(pkgOf(f), areas.ModulePath) {
			g.externalCalls(prog, f, ext)
		}
	}
	for x := range ext {
		g.ext = append(g.ext, x)
	}
}

func (g *graph) addEdge(prog *ssa.Program, seen map[edge]bool, e *callgraph.Edge) {
	a, b := e.Caller.Func, e.Callee.Func
	if !strings.HasPrefix(pkgOf(a), areas.ModulePath) || !strings.HasPrefix(pkgOf(b), areas.ModulePath) {
		return
	}
	mode, iface := "static", ""
	if e.Site != nil {
		c := e.Site.Common()
		switch {
		case c.IsInvoke():
			mode = "iface"
			iface = interfaceName(c.Value.Type())
		case c.StaticCallee() == nil:
			mode = "funcval"
		}
	}
	seen[edge{g.fileOf(prog, a), b.String(), g.fileOf(prog, b), mode, iface}] = true
}

func interfaceName(t types.Type) string {
	t = types.Unalias(t)
	if n, ok := t.(*types.Named); ok && n.Obj().Pkg() != nil {
		return n.Obj().Pkg().Path() + "." + n.Obj().Name()
	}
	return t.String()
}

func (g *graph) externalCalls(prog *ssa.Program, f *ssa.Function, out map[extCall]bool) {
	for _, b := range f.Blocks {
		for _, in := range b.Instrs {
			c, ok := in.(ssa.CallInstruction)
			if !ok {
				continue
			}
			callee := c.Common().StaticCallee()
			if callee == nil {
				continue
			}
			if to := pkgOf(callee); to != "" && !strings.HasPrefix(to, areas.ModulePath) {
				out[extCall{g.fileOf(prog, f), to, callee.String()}] = true
			}
		}
	}
}

func pkgOf(f *ssa.Function) string {
	for f.Parent() != nil {
		f = f.Parent()
	}
	if f.Pkg != nil {
		return f.Pkg.Pkg.Path()
	}
	if o := f.Origin(); o != nil && o.Pkg != nil {
		return o.Pkg.Pkg.Path()
	}
	if f.Object() != nil && f.Object().Pkg() != nil {
		return f.Object().Pkg().Path()
	}
	return ""
}

func (g *graph) fileOf(prog *ssa.Program, f *ssa.Function) string {
	for f.Parent() != nil {
		f = f.Parent()
	}
	if o := f.Origin(); o != nil {
		f = o
	}
	if f.Pos().IsValid() {
		return relTo(g.root, prog.Fset.Position(f.Pos()).Filename)
	}
	if f.Object() != nil {
		return relTo(g.root, prog.Fset.Position(f.Object().Pos()).Filename)
	}
	return ""
}

// packageOf finds a loaded package by its path relative to the module.
func (g *graph) packageOf(rel string) *packages.Package {
	var found *packages.Package
	packages.Visit(g.pkgs, nil, func(p *packages.Package) {
		if p.PkgPath == areas.ModulePath+rel {
			found = p
		}
	})
	return found
}

// externalUses lists the os, exec and network functions each area of the block calls.
func (g *graph) externalUses(areaOf *areas.Map) map[string]map[string][]string {
	kind := func(pkg string) string {
		switch pkg {
		case "os":
			return "os"
		case "os/exec":
			return "exec"
		case "net", "net/http", "crypto/tls", "google.golang.org/grpc":
			return "net"
		}
		return ""
	}
	out := map[string]map[string][]string{}
	for _, x := range g.ext {
		area := areaOf.File(x.FromFile)
		k := kind(x.To)
		if k == "" || !slices.Contains(areas.BlockAreas, area) {
			continue
		}
		if out[area] == nil {
			out[area] = map[string][]string{}
		}
		use := x.ToFn + " in " + strings.TrimPrefix(x.FromFile, areas.AppPrefix)
		out[area][k] = append(out[area][k], use)
	}
	for _, byKind := range out {
		for k := range byKind {
			slices.Sort(byKind[k])
			byKind[k] = slices.Compact(byKind[k])
		}
	}
	return out
}

// sameFolder lists, per block file of a folder that holds several areas, the core declarations of
// that folder it uses. Imports cannot show these.
func (g *graph) sameFolder(areaOf *areas.Map) map[string][]string {
	out := map[string][]string{}
	packages.Visit(g.pkgs, nil, func(p *packages.Package) {
		if !areas.Mixed(strings.TrimPrefix(p.PkgPath, areas.ModulePath)) {
			return
		}
		for id, o := range p.TypesInfo.Uses {
			if o == nil || o.Pkg() != p.Types || !o.Pos().IsValid() {
				continue
			}
			from := relTo(g.root, p.Fset.Position(id.Pos()).Filename)
			to := relTo(g.root, p.Fset.Position(o.Pos()).Filename)
			kind, name := describe(o)
			if kind == "" || !areas.IsBlock(areaOf.File(from)) || areas.IsBlock(areaOf.File(to)) {
				continue
			}
			from = strings.TrimPrefix(from, areas.AppPrefix)
			out[from] = append(out[from], name+" ("+path.Base(to)+")")
		}
	})
	for file, uses := range out {
		slices.Sort(uses)
		out[file] = slices.Compact(uses)
	}
	return out
}
