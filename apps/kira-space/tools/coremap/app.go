package main

import (
	"database/sql"
	"errors"
	"fmt"
	"go/ast"
	"go/types"
	"os"
	"path/filepath"
	"slices"
	"sort"
	"strings"

	"golang.org/x/tools/go/packages"

	"github.com/kirathecat/kira-studio/apps/kira-space/tools/coremap/areas"
	"github.com/kirathecat/kira-studio/internal/sqlitex"
)

// service is one bound service: a field of appwire.Wired that Bound returns.
type service struct {
	Field, Type, Area string
	Methods           []string
}

// hostHooks are the methods the host calls itself, never the app; boundmethods excludes the same.
var hostHooks = map[string]bool{"ServiceName": true, "ServiceStartup": true, "ServiceShutdown": true, "ServeHTTP": true}

// boundServices reads the services from appwire.Wired.Bound's list of fields.
func boundServices(areaOf *areas.Map, g *graph) ([]service, error) {
	wired := g.packageOf(areas.AppPrefix + "appwire")
	if wired == nil {
		return nil, errors.New("appwire is not part of the backend program")
	}
	var out []service
	for _, file := range wired.Syntax {
		for _, decl := range file.Decls {
			fn, ok := decl.(*ast.FuncDecl)
			if !ok || fn.Name.Name != "Bound" || fn.Recv == nil {
				continue
			}
			ast.Inspect(fn.Body, func(n ast.Node) bool {
				if sel, ok := n.(*ast.SelectorExpr); ok {
					if s, ok := describeService(areaOf, g, wired, sel); ok {
						out = append(out, s)
					}
				}
				return true
			})
		}
	}
	if len(out) == 0 {
		return nil, errors.New("found no bound service in appwire.Wired.Bound")
	}
	return out, nil
}

func describeService(areaOf *areas.Map, g *graph, wired *packages.Package, sel *ast.SelectorExpr) (service, bool) {
	ptr, ok := wired.TypesInfo.TypeOf(sel).(*types.Pointer)
	if !ok {
		return service{}, false
	}
	named, ok := ptr.Elem().(*types.Named)
	if !ok {
		return service{}, false
	}
	s := service{Field: sel.Sel.Name, Type: named.Obj().Name()}
	s.Area = areaOf.File(relTo(g.root, wired.Fset.Position(named.Obj().Pos()).Filename))
	set := types.NewMethodSet(ptr)
	for i := range set.Len() {
		if m := set.At(i).Obj(); m.Exported() && !hostHooks[m.Name()] {
			s.Methods = append(s.Methods, m.Name())
		}
	}
	return s, true
}

// tableUses runs the migrations to list the tables, then records which areas name each one.
func tableUses(root string, areaOf *areas.Map, g *graph) (map[string]map[string][]string, error) {
	tables, err := schemaTables(filepath.Join(root, areas.AppPrefix, "storage", "migrations"))
	if err != nil {
		return nil, err
	}
	byVar := map[string]string{}
	out := map[string]map[string][]string{}
	for _, t := range tables {
		byVar[strings.ReplaceAll(t, "_", "")] = t
		out[t] = map[string][]string{}
	}
	for _, r := range g.refs {
		if !strings.HasSuffix(r.To, "/kiraschema") || r.Kind != "var" {
			continue
		}
		table, ok := byVar[strings.ToLower(r.Name)]
		if !ok {
			continue
		}
		area := areaOf.File(r.FromFile)
		out[table][area] = append(out[table][area], filepath.Base(r.FromFile))
	}
	for _, byArea := range out {
		for a := range byArea {
			slices.Sort(byArea[a])
			byArea[a] = slices.Compact(byArea[a])
		}
	}
	return out, nil
}

func schemaTables(dir string) ([]string, error) {
	files, err := filepath.Glob(filepath.Join(dir, "*.sql"))
	if err != nil {
		return nil, err
	}
	sort.Strings(files)
	tmp, err := os.MkdirTemp("", "coremap-")
	if err != nil {
		return nil, err
	}
	defer os.RemoveAll(tmp)
	db, err := sqlitex.Open(filepath.Join(tmp, "schema.db"))
	if err != nil {
		return nil, err
	}
	defer db.Close()
	for _, f := range files {
		b, err := os.ReadFile(f)
		if err != nil {
			return nil, err
		}
		if _, err := db.Exec(string(b)); err != nil {
			return nil, fmt.Errorf("%s: %w", filepath.Base(f), err)
		}
	}
	rows, err := db.Query(`SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name`)
	return sqlitex.QueryAll(rows, err, func(r *sql.Rows) (string, bool, error) {
		var name string
		return name, true, r.Scan(&name)
	})
}
