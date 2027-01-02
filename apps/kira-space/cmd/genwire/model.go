package main

import (
	"errors"
	"fmt"
	"go/constant"
	"go/token"
	"go/types"
	"path"
	"reflect"
	"sort"
	"strings"

	"golang.org/x/tools/go/packages"
)

type rustKind int

const (
	kindScalar rustKind = iota // bool, numbers
	kindString
	kindJSON
	kindOption
	kindVec
	kindMap
	kindDecl
	// kindCrate is a type kira-wire writes by hand.
	kindCrate
)

// rtype is a Rust type: a builtin, a wrapper around elem, or a declared struct or newtype.
type rtype struct {
	kind rustKind
	name string // builtin name, or "i64"/"String" key type of a map
	elem *rtype
	decl *decl
	// nilable marks a byte slice: a base64 string that Go writes as null when nil.
	nilable bool
}

// writesNull reports a type Go writes as `null` when nil.
func (t *rtype) writesNull() bool { return t.kind == kindVec || t.kind == kindMap || t.nilable }

// unreadNull reports a list or map holding values that may be `null`, which serde refuses.
func (t *rtype) unreadNull() bool {
	if t == nil {
		return false
	}
	if (t.kind == kindVec || t.kind == kindMap) && t.elem.writesNull() {
		return true
	}
	return t.elem.unreadNull()
}

func refuseNull(path string) error {
	return fmt.Errorf("%s: a nil list or map nested here would fail to decode; add a decoder to kira-wire", path)
}

type declKind int

const (
	declStruct declKind = iota
	declString
	declInt
)

type decl struct {
	kind   declKind
	module string
	name   string
	// pos orders declarations within a module as the Go source does.
	pos  token.Position
	anon bool
	// sent marks a struct Go writes, whose always-written fields a decoder requires.
	sent   bool
	fields []field
	consts []konst
	base   string // integer newtypes
}

type field struct {
	ident, wire, json string
	typ               *rtype
	omitEmpty         bool
	omitZero          bool
	// promoted marks a field of an embedded pointer, which Go omits while the pointer is nil.
	promoted bool
	flatten  bool
	boxed    bool
}

type konst struct{ name, value string }

// universe is the loaded Go type information and the Rust declarations collected from it.
type universe struct {
	moved map[string]*types.Named
	fset  *token.FileSet
	pkgs  map[string]*types.Package
	alias map[string]string // package path to module name
	decls map[string]*decl  // by module.Name
	byPkg map[string]string // module name to the package path that took it
	seen  map[types.Type]*decl
	// shapes give a type that writes its own JSON the struct it writes, hand its hand-written one.
	shapes map[string]types.Type
	hand   map[string]string
}

func newUniverse(roots []*packages.Package, alias map[string]string) *universe {
	u := &universe{
		moved: map[string]*types.Named{},
		pkgs:  map[string]*types.Package{}, alias: alias, decls: map[string]*decl{},
		byPkg: map[string]string{}, seen: map[types.Type]*decl{}, shapes: map[string]types.Type{},
	}
	packages.Visit(roots, nil, func(p *packages.Package) {
		if p.Types != nil {
			u.pkgs[p.PkgPath] = p.Types
		}
	})
	if len(roots) > 0 {
		u.fset = roots[0].Fset
	}
	return u
}

// lookup finds a named type of a loaded package, exported or not.
func (u *universe) lookup(path, name string) (types.Type, error) {
	p := u.pkgs[path]
	if p == nil {
		return nil, fmt.Errorf("package %s is not loaded", path)
	}
	obj, ok := p.Scope().Lookup(name).(*types.TypeName)
	if !ok {
		return nil, fmt.Errorf("%s has no type %s", path, name)
	}
	return obj.Type(), nil
}

// fromReflect maps a type seen at run time to the loaded type information.
func (u *universe) fromReflect(t reflect.Type) (types.Type, error) {
	if t.PkgPath() != "" {
		if strings.Contains(t.Name(), "[") {
			return nil, fmt.Errorf("generic type %s is not supported", t)
		}
		return u.lookup(t.PkgPath(), t.Name())
	}
	switch t.Kind() {
	case reflect.Pointer:
		e, err := u.fromReflect(t.Elem())
		if err != nil {
			return nil, err
		}
		return types.NewPointer(e), nil
	case reflect.Slice:
		e, err := u.fromReflect(t.Elem())
		if err != nil {
			return nil, err
		}
		return types.NewSlice(e), nil
	case reflect.Map:
		k, err := u.fromReflect(t.Key())
		if err != nil {
			return nil, err
		}
		v, err := u.fromReflect(t.Elem())
		if err != nil {
			return nil, err
		}
		return types.NewMap(k, v), nil
	case reflect.Interface:
		if t.NumMethod() == 0 {
			return types.Universe.Lookup("any").Type(), nil
		}
	case reflect.Struct:
		if t.NumField() == 0 {
			return types.NewStruct(nil, nil), nil
		}
	default:
		if obj, ok := types.Universe.Lookup(t.Name()).(*types.TypeName); ok {
			return obj.Type(), nil
		}
	}
	return nil, fmt.Errorf("type %s is not supported", t)
}

func (u *universe) module(pkg *types.Package) (string, error) {
	name := u.alias[pkg.Path()]
	if name == "" {
		name = pkg.Path()[strings.LastIndexByte(pkg.Path(), '/')+1:]
		name = strings.NewReplacer("-", "_", ".", "_").Replace(name)
	}
	if prev, ok := u.byPkg[name]; ok && prev != pkg.Path() {
		return "", fmt.Errorf("packages %s and %s both map to module %s; add one to the alias table", prev, pkg.Path(), name)
	}
	if name == "channels" || name == "mod" || strings.HasSuffix(name, "_generated") || rustKeywords[name] {
		return "", fmt.Errorf("package %s maps to the reserved module %s; add an alias", pkg.Path(), name)
	}
	u.byPkg[name] = pkg.Path()
	return name, nil
}

// customJSON are the types that write their own JSON and have a mapping here.
var customJSON = map[string]*rtype{
	"time.Time":                    {kind: kindString, name: "String"},
	"encoding/json.RawMessage":     {kind: kindJSON},
	"encoding/json/jsontext.Value": {kind: kindJSON},
}

func hasMarshaler(t types.Type) bool {
	set := types.NewMethodSet(types.NewPointer(t))
	for i := range set.Len() {
		switch set.At(i).Obj().Name() {
		case "MarshalJSON", "MarshalJSONTo", "MarshalText":
			return true
		}
	}
	return false
}

// rust maps a Go type to its Rust type. path names the field or method that led here, so an
// unsupported type is reported where it is used.
func (u *universe) rust(t types.Type, path string) (*rtype, error) {
	switch x := types.Unalias(t).(type) {
	case *types.Named:
		return u.named(x, path)
	case *types.Basic:
		return basic(x, path)
	case *types.Pointer:
		e, err := u.rust(x.Elem(), path)
		if err != nil {
			return nil, err
		}
		if e.kind == kindOption {
			return e, nil
		}
		return &rtype{kind: kindOption, elem: e}, nil
	case *types.Slice:
		if b, ok := types.Unalias(x.Elem()).(*types.Basic); ok && b.Kind() == types.Byte {
			return &rtype{kind: kindString, name: "String", nilable: true}, nil
		}
		return u.list(x.Elem(), path)
	case *types.Array:
		return u.list(x.Elem(), path)
	case *types.Map:
		key, ok := x.Key().Underlying().(*types.Basic)
		if !ok {
			return nil, fmt.Errorf("%s: map key %s is not supported", path, x.Key())
		}
		keyName := "String"
		if key.Info()&types.IsInteger != 0 {
			keyName = "i64"
		}
		v, err := u.rust(x.Elem(), path+"[]")
		if err != nil {
			return nil, err
		}
		return &rtype{kind: kindMap, name: keyName, elem: v}, nil
	case *types.Struct:
		if x.NumFields() == 0 {
			return &rtype{kind: kindCrate, name: "Empty"}, nil
		}
	case *types.Interface:
		if x.Empty() {
			return &rtype{kind: kindJSON}, nil
		}
	}
	return nil, fmt.Errorf("%s: type %s is not supported", path, t)
}

func (u *universe) list(elem types.Type, path string) (*rtype, error) {
	e, err := u.rust(elem, path+"[]")
	if err != nil {
		return nil, err
	}
	return &rtype{kind: kindVec, elem: e}, nil
}

func basic(b *types.Basic, path string) (*rtype, error) {
	name := map[types.BasicKind]string{
		types.Bool: "bool", types.Int: "i64", types.Int64: "i64", types.Int32: "i32", types.Int16: "i16",
		types.Int8: "i8", types.Uint: "u64", types.Uint64: "u64", types.Uintptr: "u64", types.Uint32: "u32",
		types.Uint16: "u16", types.Uint8: "u8", types.Float64: "f64", types.Float32: "f32",
	}[b.Kind()]
	switch {
	case b.Kind() == types.String:
		return &rtype{kind: kindString, name: "String"}, nil
	case name != "":
		return &rtype{kind: kindScalar, name: name}, nil
	}
	return nil, fmt.Errorf("%s: type %s is not supported", path, b)
}

func (u *universe) named(n *types.Named, path string) (*rtype, error) {
	obj := n.Obj()
	if d, ok := u.seen[n]; ok {
		return &rtype{kind: kindDecl, decl: d}, nil
	}
	if obj.Pkg() != nil {
		to, err := u.sameAs(n)
		if err != nil {
			return nil, err
		}
		if to != n {
			return u.rust(to, path)
		}
		if t, ok, err := u.mapped(n, path); ok {
			return t, err
		}
	}
	if n.TypeArgs().Len() > 0 {
		return nil, fmt.Errorf("%s: generic type %s is not supported", path, n)
	}
	if hasMarshaler(n) {
		return nil, fmt.Errorf("%s: type %s writes its own JSON and has no mapping", path, n)
	}
	switch under := n.Underlying().(type) {
	case *types.Struct:
		return u.structDecl(n, under, path)
	case *types.Basic:
		return u.namedBasic(n, under, path)
	}
	return u.rust(n.Underlying(), path)
}

// movedWire names the types written in another module than their package's: the one whose plain
// types declare the same shape.
var movedWire = map[string]string{
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge.IDArgs": "github.com/kirathecat/kira-studio/internal/prompts",
}

// sameAs is the type n is written as.
func (u *universe) sameAs(n *types.Named) (*types.Named, error) {
	obj := n.Obj()
	if obj.Pkg() == nil {
		return n, nil
	}
	key := obj.Pkg().Path() + "." + obj.Name()
	to, ok := movedWire[key]
	if !ok {
		return n, nil
	}
	if moved := u.moved[key]; moved != nil {
		return moved, nil
	}
	pkg := types.NewPackage(to, path.Base(to))
	moved := types.NewNamed(types.NewTypeName(obj.Pos(), pkg, obj.Name(), nil), n.Underlying(), nil)
	u.moved[key] = moved
	return moved, nil
}

// mapped is n's type when a table names it; ok is false when none does.
func (u *universe) mapped(n *types.Named, path string) (t *rtype, ok bool, err error) {
	key := n.Obj().Pkg().Path() + "." + n.Obj().Name()
	if t, ok := customJSON[key]; ok {
		return t, true, nil
	}
	if name, ok := u.hand[key]; ok {
		if name == "Json" {
			return &rtype{kind: kindJSON}, true, nil
		}
		return &rtype{kind: kindCrate, name: name}, true, nil
	}
	if shape, ok := u.shapes[key]; ok {
		t, err := u.structDecl(n, shape.Underlying().(*types.Struct), path)
		return t, true, err
	}
	return nil, false, nil
}

// structDecl declares n with the fields of s. It is seen before its fields, which may name it.
func (u *universe) structDecl(n *types.Named, s *types.Struct, path string) (*rtype, error) {
	d, err := u.declare(n.Obj(), declStruct)
	if err != nil {
		return nil, err
	}
	u.seen[n] = d
	d.fields, err = u.fields(s, d, path)
	return &rtype{kind: kindDecl, decl: d}, err
}

// namedBasic declares an integer type, or a string type with constants, as an enumeration; any
// other basic type is its underlying one.
func (u *universe) namedBasic(n *types.Named, under *types.Basic, path string) (*rtype, error) {
	consts := u.consts(n)
	isString := under.Info()&types.IsString != 0
	if (!isString || len(consts) == 0) && under.Info()&types.IsInteger == 0 {
		return basic(under, path)
	}
	kind := declString
	var base string
	if !isString {
		kind = declInt
		t, err := basic(under, path)
		if err != nil {
			return nil, err
		}
		base = t.name
	}
	d, err := u.declare(n.Obj(), kind)
	if err != nil {
		return nil, err
	}
	d.base = base
	d.consts, err = constNames(n.Obj(), consts, isString)
	if err != nil {
		return nil, err
	}
	u.seen[n] = d
	return &rtype{kind: kindDecl, decl: d}, nil
}

func (u *universe) declare(obj *types.TypeName, kind declKind) (*decl, error) {
	module, err := u.module(obj.Pkg())
	if err != nil {
		return nil, err
	}
	d := &decl{kind: kind, module: module, name: upperCamel(obj.Name()), pos: u.fset.Position(obj.Pos())}
	key := module + "." + d.name
	if _, ok := u.decls[key]; ok {
		return nil, fmt.Errorf("two Go types of %s map to %s", obj.Pkg().Path(), key)
	}
	u.decls[key] = d
	return d, nil
}

// consts are the package-level constants of exactly type n, in source order.
func (u *universe) consts(n *types.Named) []*types.Const {
	var out []*types.Const
	scope := n.Obj().Pkg().Scope()
	for _, name := range scope.Names() {
		if c, ok := scope.Lookup(name).(*types.Const); ok && types.Identical(c.Type(), n) {
			out = append(out, c)
		}
	}
	sort.SliceStable(out, func(i, j int) bool {
		return before(u.fset.Position(out[i].Pos()), u.fset.Position(out[j].Pos()))
	})
	return out
}

// constNames names a string constant after its value and an integer constant after its Go name
// without the type's prefix.
func constNames(obj *types.TypeName, consts []*types.Const, isString bool) ([]konst, error) {
	var out []konst
	names := map[string]string{}
	for _, c := range consts {
		var k konst
		if isString {
			value := constant.StringVal(c.Val())
			k = konst{name: screaming(value), value: value}
		} else {
			short := strings.TrimPrefix(c.Name(), obj.Name())
			if short == "" {
				short = c.Name()
			}
			k = konst{name: screaming(short), value: c.Val().ExactString()}
		}
		if prev, ok := names[k.name]; ok {
			if prev == k.value {
				continue
			}
			return nil, fmt.Errorf("%s: two constants map to %s", obj.Name(), k.name)
		}
		names[k.name] = k.value
		out = append(out, k)
	}
	return out, nil
}

type jsonField struct {
	name      string
	tagged    bool
	depth     int
	order     []int
	typ       types.Type
	owner     string
	omitEmpty bool
	omitZero  bool
	flatten   bool
	promoted  bool
	// nullable keeps a nil list or map apart from an empty one.
	nullable bool
}

// jsonFields applies the encoding/json rules: exported fields, embedded structs flattened, and of
// two fields with one name the shallower or the tagged one, else neither.
func jsonFields(s *types.Struct, path string) ([]jsonField, error) {
	w := fieldWalk{path: path, visited: map[*types.Struct]bool{}}
	if err := w.walk(s, 0, nil); err != nil {
		return nil, err
	}
	return dominantFields(w.all), nil
}

// fieldWalk collects every field a struct and its embedded structs offer.
type fieldWalk struct {
	path    string
	visited map[*types.Struct]bool
	all     []jsonField
	// promoted counts the embedded pointers above the struct being walked.
	promoted int
}

func (w *fieldWalk) walk(s *types.Struct, depth int, order []int) error {
	if w.visited[s] {
		return nil
	}
	w.visited[s] = true
	defer delete(w.visited, s)
	for i := range s.NumFields() {
		v := s.Field(i)
		tag := reflect.StructTag(s.Tag(i)).Get("json")
		if tag == "-" {
			continue
		}
		name, opts, _ := strings.Cut(tag, ",")
		at := append(append([]int{}, order...), i)
		if es, ok := embeddedStruct(v); ok && name == "" {
			_, pointer := types.Unalias(v.Type()).Underlying().(*types.Pointer)
			if pointer {
				w.promoted++
			}
			err := w.walk(es, depth+1, at)
			if pointer {
				w.promoted--
			}
			if err != nil {
				return err
			}
			continue
		}
		if !v.Exported() {
			continue
		}
		f := jsonField{name: name, tagged: name != "", depth: depth, order: at, typ: v.Type(), owner: v.Name(), promoted: w.promoted > 0}
		if f.name == "" {
			f.name = v.Name()
		}
		f.nullable = reflect.StructTag(s.Tag(i)).Get("genwire") == "nullable"
		if err := f.options(opts); err != nil {
			return fmt.Errorf("%s.%s: %w", w.path, v.Name(), err)
		}
		w.all = append(w.all, f)
	}
	return nil
}

// embeddedStruct is the struct v embeds, directly or by pointer: a nil embedded pointer omits its
// fields, which then read as their zero values.
func embeddedStruct(v *types.Var) (*types.Struct, bool) {
	if !v.Embedded() {
		return nil, false
	}
	t := types.Unalias(v.Type())
	if p, ok := t.Underlying().(*types.Pointer); ok {
		t = types.Unalias(p.Elem())
	}
	s, ok := t.Underlying().(*types.Struct)
	return s, ok
}

func (f *jsonField) options(opts string) error {
	for o := range strings.SplitSeq(opts, ",") {
		switch o {
		case "omitempty":
			f.omitEmpty = true
		case "omitzero":
			f.omitZero = true
		// Not an encoding/json option: only the shapes use it.
		case "flatten":
			f.flatten = true
		case "string":
			return errors.New("the string option is not supported")
		}
	}
	return nil
}

// dominantFields drops the hidden fields of each name and keeps the declaration order.
func dominantFields(all []jsonField) []jsonField {
	byName := map[string][]jsonField{}
	for _, f := range all {
		byName[f.name] = append(byName[f.name], f)
	}
	var out []jsonField
	for _, group := range byName {
		sort.SliceStable(group, func(i, j int) bool {
			if group[i].depth != group[j].depth {
				return group[i].depth < group[j].depth
			}
			return group[i].tagged && !group[j].tagged
		})
		if len(group) > 1 && group[0].depth == group[1].depth && group[0].tagged == group[1].tagged {
			continue
		}
		out = append(out, group[0])
	}
	sort.Slice(out, func(i, j int) bool { return lessOrder(out[i].order, out[j].order) })
	return out
}

func lessOrder(a, b []int) bool {
	for i := 0; i < len(a) && i < len(b); i++ {
		if a[i] != b[i] {
			return a[i] < b[i]
		}
	}
	return len(a) < len(b)
}

func (u *universe) fields(s *types.Struct, owner *decl, path string) ([]field, error) {
	list, err := jsonFields(s, path)
	if err != nil {
		return nil, err
	}
	var out []field
	idents := map[string]bool{}
	for _, f := range list {
		at := path + "." + f.owner
		t, err := u.fieldType(f.typ, owner, f.owner, at)
		if err != nil {
			return nil, err
		}
		if f.nullable {
			if t.kind != kindVec && t.kind != kindMap {
				return nil, fmt.Errorf("%s: genwire:\"nullable\" needs a list or map", at)
			}
			t = &rtype{kind: kindOption, elem: t}
		}
		// A map field's own values have a decoder; nothing reads a null nested deeper.
		inner := t
		if t.kind == kindMap && t.elem.writesNull() {
			inner = t.elem
		}
		if inner.unreadNull() {
			return nil, refuseNull(at)
		}
		ident, wire := rustField(f.name)
		if idents[ident] {
			return nil, fmt.Errorf("%s: two fields map to %s", at, ident)
		}
		idents[ident] = true
		out = append(out, field{ident: ident, wire: wire, json: f.name, typ: t, omitEmpty: f.omitEmpty, omitZero: f.omitZero, promoted: f.promoted, flatten: f.flatten})
	}
	return out, nil
}

// fieldType declares an anonymous struct, named after its owner and field, before mapping it.
func (u *universe) fieldType(t types.Type, owner *decl, goName, path string) (*rtype, error) {
	switch x := types.Unalias(t).(type) {
	case *types.Struct:
		if x.NumFields() == 0 {
			break
		}
		d := &decl{kind: declStruct, module: owner.module, name: owner.name + upperCamel(goName), pos: owner.pos, anon: true}
		key := d.module + "." + d.name
		if _, ok := u.decls[key]; ok {
			return nil, fmt.Errorf("%s: the anonymous struct name %s is taken", path, key)
		}
		u.decls[key] = d
		var err error
		d.fields, err = u.fields(x, d, path)
		return &rtype{kind: kindDecl, decl: d}, err
	case *types.Pointer:
		e, err := u.fieldType(x.Elem(), owner, goName, path)
		if err != nil || e.kind == kindOption {
			return e, err
		}
		return &rtype{kind: kindOption, elem: e}, nil
	case *types.Slice:
		if _, ok := types.Unalias(x.Elem()).(*types.Struct); ok {
			e, err := u.fieldType(x.Elem(), owner, goName, path+"[]")
			if err != nil {
				return nil, err
			}
			return &rtype{kind: kindVec, elem: e}, nil
		}
	case *types.Map:
		if _, ok := types.Unalias(x.Elem()).(*types.Struct); ok {
			e, err := u.fieldType(x.Elem(), owner, goName, path+"[]")
			if err != nil {
				return nil, err
			}
			return &rtype{kind: kindMap, name: "String", elem: e}, nil
		}
	}
	return u.rust(t, path)
}

// markSent marks every struct reachable from a value Go writes.
func markSent(t *rtype) {
	if t == nil {
		return
	}
	if t.kind != kindDecl {
		markSent(t.elem)
		return
	}
	if t.decl.kind != declStruct || t.decl.sent {
		return
	}
	t.decl.sent = true
	for _, f := range t.decl.fields {
		markSent(f.typ)
	}
}

// boxRecursive boxes every by-value field whose struct contains its owner by value again.
func (u *universe) boxRecursive() {
	byValue := func(f field) *decl {
		t := f.typ
		if t.kind == kindOption {
			t = t.elem
		}
		if t.kind == kindDecl && t.decl.kind == declStruct {
			return t.decl
		}
		return nil
	}
	var reaches func(from, to *decl, seen map[*decl]bool) bool
	reaches = func(from, to *decl, seen map[*decl]bool) bool {
		if from == to {
			return true
		}
		if seen[from] {
			return false
		}
		seen[from] = true
		for _, f := range from.fields {
			if d := byValue(f); d != nil && reaches(d, to, seen) {
				return true
			}
		}
		return false
	}
	for _, d := range u.sorted() {
		for i, f := range d.fields {
			if next := byValue(f); next != nil && reaches(next, d, map[*decl]bool{}) {
				d.fields[i].boxed = true
			}
		}
	}
}

func before(a, b token.Position) bool {
	if a.Filename != b.Filename {
		return a.Filename < b.Filename
	}
	if a.Line != b.Line {
		return a.Line < b.Line
	}
	return a.Column < b.Column
}

func (u *universe) sorted() []*decl {
	out := make([]*decl, 0, len(u.decls))
	for _, d := range u.decls {
		out = append(out, d)
	}
	sort.Slice(out, func(i, j int) bool {
		a, b := out[i], out[j]
		switch {
		case a.module != b.module:
			return a.module < b.module
		case a.pos != b.pos:
			return before(a.pos, b.pos)
		default:
			return a.name < b.name
		}
	})
	return out
}

// ordered lists a module's declarations in source order, each after the ones it uses; an anonymous
// struct comes just before its owner.
func ordered(decls []*decl) []*decl {
	var out []*decl
	done := map[*decl]bool{}
	var visit func(d *decl)
	visit = func(d *decl) {
		if done[d] {
			return
		}
		done[d] = true
		var anon []*decl
		var uses func(t *rtype)
		uses = func(t *rtype) {
			switch {
			case t == nil:
			case t.kind != kindDecl:
				uses(t.elem)
			case t.decl.module != d.module:
			case t.decl.anon:
				for _, f := range t.decl.fields {
					uses(f.typ)
				}
				anon = append(anon, t.decl)
			default:
				visit(t.decl)
			}
		}
		for _, f := range d.fields {
			uses(f.typ)
		}
		for _, a := range anon {
			visit(a)
		}
		out = append(out, d)
	}
	for _, d := range decls {
		if !d.anon {
			visit(d)
		}
	}
	return out
}
