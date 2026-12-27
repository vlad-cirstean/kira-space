package main

import (
	"fmt"
	"go/types"
	"slices"
	"strings"
)

const repoModule = "github.com/kirathecat/kira-studio/"

// parse reads a contract type expression: []X, map[string]X, *X, any, a builtin, or
// module.Type with the module name the generated code uses.
func (u *universe) parse(expr string) (types.Type, error) {
	switch {
	case strings.HasPrefix(expr, "[]"):
		e, err := u.parse(expr[2:])
		if err != nil {
			return nil, err
		}
		return types.NewSlice(e), nil
	case strings.HasPrefix(expr, "map[string]"):
		e, err := u.parse(expr[len("map[string]"):])
		if err != nil {
			return nil, err
		}
		return types.NewMap(types.Typ[types.String], e), nil
	case strings.HasPrefix(expr, "*"):
		e, err := u.parse(expr[1:])
		if err != nil {
			return nil, err
		}
		return types.NewPointer(e), nil
	}
	if obj, ok := types.Universe.Lookup(expr).(*types.TypeName); ok {
		return obj.Type(), nil
	}
	mod, name, ok := strings.Cut(expr, ".")
	if !ok {
		return nil, fmt.Errorf("type expression %q is not understood", expr)
	}
	var found []string
	for path, p := range u.pkgs {
		if !strings.HasPrefix(path, repoModule) {
			continue
		}
		m := u.alias[path]
		if m == "" {
			m = path[strings.LastIndexByte(path, '/')+1:]
		}
		if _, ok := p.Scope().Lookup(name).(*types.TypeName); ok && m == mod {
			found = append(found, path)
		}
	}
	if len(found) != 1 {
		slices.Sort(found)
		return nil, fmt.Errorf("type expression %q matches %d types %v", expr, len(found), found)
	}
	return u.lookup(found[0], name)
}
