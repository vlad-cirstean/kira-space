package door_test

import (
	"bytes"
	"encoding/json"
	"fmt"
	"go/ast"
	"go/parser"
	"go/token"
	"log/slog"
	"os"
	"path/filepath"
	"reflect"
	"slices"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/channeltypes"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door/in"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door/out"
)

// declared are the types of one kind that a package's source declares.
func declared[K ast.Expr](t *testing.T, dir string) []string {
	t.Helper()
	files, err := filepath.Glob(dir + "/*.go")
	if err != nil {
		t.Fatal(err)
	}
	var names []string
	for _, path := range files {
		f, err := parser.ParseFile(token.NewFileSet(), path, nil, 0)
		if err != nil {
			t.Fatal(err)
		}
		if strings.HasSuffix(path, "_test.go") {
			continue
		}
		ast.Inspect(f, func(n ast.Node) bool {
			if s, ok := n.(*ast.TypeSpec); ok {
				if _, ok := s.Type.(K); ok {
					names = append(names, s.Name.Name)
				}
			}
			return true
		})
	}
	slices.Sort(names)
	return names
}

// Rows panics on a method of another shape.
func TestEveryGroupIsListed(t *testing.T) {
	for dir, groups := range map[string][]reflect.Type{"in": in.Groups, "out": out.Groups} {
		var listed []string
		for _, g := range groups {
			listed = append(listed, g.Name())
		}
		slices.Sort(listed)
		if want := declared[*ast.InterfaceType](t, dir); !slices.Equal(listed, want) {
			t.Errorf("%s.Groups lists %v, the package declares %v", dir, listed, want)
		}
		door.Rows(groups...)
	}
}

func TestCallList(t *testing.T) {
	var got []string
	for _, r := range append(out.Rows(), in.Rows()...) {
		got = append(got, r.Name)
	}
	got = append(got, out.Channels...)
	slices.Sort(got)
	if d := slices.Compact(slices.Clone(got)); len(d) != len(got) {
		t.Errorf("a name is listed twice: %v", got)
	}
	data, err := os.ReadFile("testdata/calls.txt")
	if err != nil {
		t.Fatal(err)
	}
	want := strings.Fields(string(data))
	if !slices.Equal(got, want) {
		t.Errorf("testdata/calls.txt differs from the doors. Removing a line is fine, adding one needs a "+
			"change in SPEC.md.\ngot:\n%s", strings.Join(got, "\n"))
	}
}

func TestChannelsHaveRows(t *testing.T) {
	rows := map[string]bool{}
	for _, r := range channeltypes.Rows {
		rows[r.Name] = true
	}
	for _, c := range out.Channels {
		if !rows[c] {
			t.Errorf("channel %s has no row in channeltypes", c)
		}
	}
}

// secretHolders are the types of the messages, field types included, that hold a Secret at any depth.
func secretHolders(t *testing.T) []reflect.Type {
	seen := map[reflect.Type]bool{}
	var holds func(reflect.Type) bool
	holds = func(typ reflect.Type) bool {
		if h, ok := seen[typ]; ok {
			return h
		}
		seen[typ] = false
		h := typ == reflect.TypeFor[door.Secret]()
		switch typ.Kind() {
		case reflect.Struct:
			for f := range typ.Fields() {
				h = holds(f.Type) || h
			}
		case reflect.Map:
			h = holds(typ.Key()) || h
			h = holds(typ.Elem()) || h
		case reflect.Slice, reflect.Array, reflect.Pointer:
			h = holds(typ.Elem()) || h
		case reflect.Interface:
			t.Errorf("a message field has the open type %s, which may hold a Secret", typ)
		}
		seen[typ] = h
		return h
	}
	for _, r := range append(out.Rows(), in.Rows()...) {
		holds(r.Args)
		if r.Result != nil {
			holds(r.Result)
		}
	}
	names := map[string]bool{}
	var held []reflect.Type
	for typ, h := range seen {
		names[typ.Name()] = true
		if h {
			held = append(held, typ)
		}
	}
	// A struct no row reaches would escape this walk.
	for _, name := range declared[*ast.StructType](t, ".") {
		if name != "Row" && !names[name] {
			t.Errorf("door.%s is in no door method", name)
		}
	}
	return held
}

// fill puts value into every Secret below v, with one element in each slice and map.
func fill(v reflect.Value, value string) {
	switch v.Kind() {
	case reflect.String:
		if v.Type() == reflect.TypeFor[door.Secret]() {
			v.SetString(value)
		}
	case reflect.Struct:
		for _, f := range v.Fields() {
			fill(f, value)
		}
	case reflect.Array:
		for i := range v.Len() {
			fill(v.Index(i), value)
		}
	case reflect.Slice:
		v.Set(reflect.MakeSlice(v.Type(), 1, 1))
		fill(v.Index(0), value)
	case reflect.Map:
		elem := reflect.New(v.Type().Elem()).Elem()
		fill(elem, value)
		v.Set(reflect.MakeMap(v.Type()))
		v.SetMapIndex(reflect.Zero(v.Type().Key()), elem)
	case reflect.Pointer:
		v.Set(reflect.New(v.Type().Elem()))
		fill(v.Elem(), value)
	}
}

func TestSecretIsNeverPrinted(t *testing.T) {
	const value = "s3cr3t-value"
	holders := secretHolders(t)
	if len(holders) == 0 {
		t.Fatal("no message holds a Secret")
	}
	for _, typ := range holders {
		p := reflect.New(typ)
		fill(p.Elem(), value)
		var log bytes.Buffer
		text := slog.New(slog.NewTextHandler(&log, nil))
		asJSON := slog.New(slog.NewJSONHandler(&log, nil))
		for _, m := range []any{p.Elem().Interface(), p.Interface()} {
			for _, verb := range []string{"%v", "%+v", "%#v", "%s", "%q", "%x"} {
				fmt.Fprintf(&log, verb+"\n", m)
			}
			text.Info("message", "m", m)
			asJSON.Info("message", "m", m)
		}
		if out := log.String(); strings.Contains(out, value) || strings.Contains(out, fmt.Sprintf("%x", value)) {
			t.Errorf("%s prints a secret value:\n%s", typ, out)
		}
		wire, err := json.Marshal(p.Interface())
		if err != nil || !strings.Contains(string(wire), value) {
			t.Errorf("%s loses the value on the wire: %s %v", typ, wire, err)
		}
	}
}
