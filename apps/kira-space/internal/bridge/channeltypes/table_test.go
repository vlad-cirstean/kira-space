package channeltypes_test

import (
	"go/ast"
	"go/constant"
	"go/types"
	"strconv"
	"strings"
	"testing"

	"golang.org/x/tools/go/packages"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/channeltypes"
)

// A channel constant is a string constant named Channel…, and a git event a literal name a
// *gitsession.Conn emits. ipcfixture's constants name invoke channels of a test harness.
func TestEveryChannelHasARow(t *testing.T) {
	rows := map[string]bool{}
	for _, r := range channeltypes.Rows {
		if rows[r.Name] {
			t.Errorf("channel %q has two rows", r.Name)
		}
		rows[r.Name] = true
	}

	pkgs, err := packages.Load(&packages.Config{
		Mode: packages.NeedName | packages.NeedSyntax | packages.NeedTypes | packages.NeedTypesInfo,
		Dir:  "../../../../..",
	}, "./internal/...", "./apps/kira-space/internal/...")
	if err != nil {
		t.Fatal(err)
	}
	declared := map[string]bool{}
	for _, p := range pkgs {
		if len(p.Errors) > 0 {
			t.Fatalf("load %s: %v", p.PkgPath, p.Errors[0])
		}
		if strings.HasSuffix(p.PkgPath, "/ipcfixture") {
			continue
		}
		scope := p.Types.Scope()
		for _, name := range scope.Names() {
			c, ok := scope.Lookup(name).(*types.Const)
			if ok && strings.HasPrefix(name, "Channel") && c.Val().Kind() == constant.String {
				declared[constant.StringVal(c.Val())] = true
			}
		}
		for _, f := range p.Syntax {
			ast.Inspect(f, func(n ast.Node) bool {
				if event, ok := connEmit(p.TypesInfo, n); ok {
					declared[bridge.GitEventPrefix+event] = true
				}
				return true
			})
		}
	}
	if len(declared) < 90 {
		t.Fatalf("found %d channels, the walk is out of date", len(declared))
	}
	for name := range declared {
		if !rows[name] {
			t.Errorf("channel %q has no row", name)
		}
	}
	for name := range rows {
		if !declared[name] {
			t.Errorf("row %q names no channel", name)
		}
	}
}

// connEmit reports the event name of a conn.Emit("name", payload) call.
func connEmit(info *types.Info, n ast.Node) (string, bool) {
	call, ok := n.(*ast.CallExpr)
	if !ok || len(call.Args) != 2 {
		return "", false
	}
	sel, ok := call.Fun.(*ast.SelectorExpr)
	if !ok || sel.Sel.Name != "Emit" {
		return "", false
	}
	recv := info.TypeOf(sel.X)
	if recv == nil || !strings.HasSuffix(recv.String(), "/gitsession.Conn") {
		return "", false
	}
	lit, ok := call.Args[0].(*ast.BasicLit)
	if !ok {
		return "", false
	}
	name, err := strconv.Unquote(lit.Value)
	return name, err == nil
}
