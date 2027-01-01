// Package coverage fails when a bound method or git request has no flow-test call; name match
// only; exemptions in exempt.txt as `name: reason`.
package coverage_test

import (
	"go/ast"
	"go/parser"
	"go/token"
	"os"
	"reflect"
	"strconv"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/api"
	"github.com/kirathecat/kira-studio/internal/flowtest"
)

func TestMain(m *testing.M) { os.Exit(rig.Main(m)) }

// gitRequests reads the request names the git router serves: requestHandlers keys plus Stream
// cases; the table is unexported, so parse the source.
func gitRequests(t *testing.T) []string {
	t.Helper()
	f, err := parser.ParseFile(token.NewFileSet(), "../../gitrpc/handlers.go", nil, 0)
	if err != nil {
		t.Fatal(err)
	}
	var out []string
	add := func(e ast.Expr) {
		if l, ok := e.(*ast.BasicLit); ok && l.Kind == token.STRING {
			s, _ := strconv.Unquote(l.Value)
			out = append(out, s)
		}
	}
	ast.Inspect(f, func(n ast.Node) bool {
		switch x := n.(type) {
		case *ast.ValueSpec:
			if len(x.Names) == 1 && x.Names[0].Name == "requestHandlers" && len(x.Values) == 1 {
				if cl, ok := x.Values[0].(*ast.CompositeLit); ok {
					for _, e := range cl.Elts {
						add(e.(*ast.KeyValueExpr).Key)
					}
				}
			}
		case *ast.CaseClause:
			for _, e := range x.List {
				add(e)
			}
		}
		return true
	})
	if len(out) < 20 {
		t.Fatalf("parsed %d git requests from handlers.go, parser out of date", len(out))
	}
	return out
}

// boundMethods reads the generated client of every bound service but Test; wireapp's parity test
// holds it equal to what the backend binds.
func boundMethods(t *testing.T) []string {
	t.Helper()
	fields := reflect.ValueOf(api.New(nil)).Elem()
	var svcs []any
	for i := range fields.NumField() {
		if fields.Type().Field(i).Name != "Test" {
			svcs = append(svcs, fields.Field(i).Interface())
		}
	}
	out := flowtest.BoundMethods(svcs)
	if len(out) < 500 {
		t.Fatalf("read %d bound methods from the client, reflection out of date", len(out))
	}
	return out
}

func TestEveryBoundMethodAndRequestHasAFlow(t *testing.T) {
	names := append(boundMethods(t), gitRequests(t)...)
	flowtest.CheckCoverage(t, "bound", names, "..", ".", "exempt.txt")
}
