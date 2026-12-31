package main

import (
	"go/ast"
	"go/token"
	"go/types"
	"strconv"
	"strings"
	"time"
	"unicode"
)

// literal evaluates a string literal or a concatenation of them.
func literal(e ast.Expr) (string, bool) {
	switch x := e.(type) {
	case *ast.BasicLit:
		if x.Kind != token.STRING {
			return "", false
		}
		s, err := strconv.Unquote(x.Value)
		return s, err == nil
	case *ast.BinaryExpr:
		if x.Op != token.ADD {
			return "", false
		}
		a, ok1 := literal(x.X)
		b, ok2 := literal(x.Y)
		return a + b, ok1 && ok2
	case *ast.ParenExpr:
		return literal(x.X)
	}
	return "", false
}

// named is the literal value of e, else its source text.
func named(e ast.Expr) string {
	if s, ok := literal(e); ok {
		return s
	}
	return types.ExprString(e)
}

func hasLetter(s string) bool {
	// Verbs such as %v name nothing.
	for _, verb := range []string{"%v", "%+v", "%#v", "%q", "%s", "%d", "%T", "%w"} {
		s = strings.ReplaceAll(s, verb, "")
	}
	return strings.IndexFunc(s, unicode.IsLetter) >= 0
}

var timeUnits = map[string]time.Duration{
	"Nanosecond": time.Nanosecond, "Microsecond": time.Microsecond, "Millisecond": time.Millisecond,
	"Second": time.Second, "Minute": time.Minute, "Hour": time.Hour,
}

// duration evaluates a constant expression built on a time unit. unit tells a duration from a bare
// number.
func duration(e ast.Expr, consts map[string]ast.Expr, depth int) (d time.Duration, unit, ok bool) {
	if depth > 10 {
		return 0, false, false
	}
	switch x := e.(type) {
	case *ast.BasicLit:
		n, err := strconv.ParseInt(x.Value, 0, 64)
		return time.Duration(n), false, err == nil && x.Kind == token.INT
	case *ast.ParenExpr:
		return duration(x.X, consts, depth+1)
	case *ast.Ident:
		if v := consts[x.Name]; v != nil {
			return duration(v, consts, depth+1)
		}
	case *ast.SelectorExpr:
		if id, isID := x.X.(*ast.Ident); isID && id.Name == "time" {
			u, known := timeUnits[x.Sel.Name]
			return u, known, known
		}
	case *ast.CallExpr:
		if types.ExprString(x.Fun) == "time.Duration" && len(x.Args) == 1 {
			return duration(x.Args[0], consts, depth+1)
		}
	case *ast.BinaryExpr:
		a, au, ok1 := duration(x.X, consts, depth+1)
		b, bu, ok2 := duration(x.Y, consts, depth+1)
		if !ok1 || !ok2 {
			return 0, false, false
		}
		switch x.Op {
		case token.MUL:
			return a * b, au || bu, true
		case token.ADD:
			return a + b, au || bu, true
		case token.SUB:
			return a - b, au || bu, true
		case token.QUO:
			if b != 0 {
				return a / b, au, true
			}
		default:
		}
	}
	return 0, false, false
}
