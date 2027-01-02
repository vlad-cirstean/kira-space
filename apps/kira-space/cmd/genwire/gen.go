package main

import (
	"bytes"
	"context"
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"fmt"
	"go/constant"
	"go/types"
	"maps"
	"os"
	"reflect"
	"slices"
	"sort"
	"strings"
	"time"

	"golang.org/x/tools/go/packages"

	goblock "github.com/kirathecat/kira-studio/apps/kira-space/internal/block"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/internal/boundmethods"
	"github.com/kirathecat/kira-studio/internal/procgroup"
	"github.com/kirathecat/kira-studio/internal/sidecar/hostcall"
)

const (
	rustfmtTimeout = time.Minute
	// doorsFile holds the recorded values of every door.
	doorsFile = "doors.json"
	ipcerrPkg = "github.com/kirathecat/kira-studio/internal/ipcerr"
	// doorPkg and mcpcallPkg hold the values both sides name.
	doorPkg    = "github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	mcpcallPkg = "github.com/kirathecat/kira-studio/internal/mcpcall"
)

// input is what the generated types cover.
type input struct {
	services []any
	channels []bridge.ChannelRow
	// doorOut are the Go block's calls and notices to the core, doorIn the core's calls into it.
	doorOut, doorIn []door.Row
	// streams names the JSON structs of the two stream protocols.
	streams []streamType
	// testCalls and testAsks are a test build's calls, in and out. Only the Go copy covers them.
	testCalls []hostcall.Method
	testAsks  []hostcall.Method
	// exprs are the type expressions the contract table names.
	exprs []string
	// patterns are the packages to load.
	patterns []string
	alias    map[string]string
	// shapes and handWritten are keyed by "package/path.Name"; a shape is a value of a type of
	// this command.
	shapes      map[string]any
	handWritten map[string]string
	// dir is the module directory the packages load from.
	dir string
}

// output is the generated source, unformatted: modules by name, and the registry of the contract
// test.
type output struct {
	modules  map[string]string
	registry string
	// goFiles renders the test copy of the wire types for a schema hash.
	goFiles func(hash string) (map[string]string, error)
}

func load(dir string, patterns []string) ([]*packages.Package, error) {
	pkgs, err := packages.Load(&packages.Config{
		Mode:       packages.NeedName | packages.NeedTypes | packages.NeedSyntax | packages.NeedImports | packages.NeedDeps,
		Dir:        dir,
		BuildFlags: []string{"-tags=server"},
	}, patterns...)
	if err != nil {
		return nil, err
	}
	for _, p := range pkgs {
		for _, e := range p.Errors {
			return nil, fmt.Errorf("load %s: %w", p.PkgPath, e)
		}
	}
	return pkgs, nil
}

func generate(in input) (*output, error) {
	pkgs, err := load(in.dir, in.patterns)
	if err != nil {
		return nil, err
	}
	u := newUniverse(pkgs, in.alias)
	u.hand = in.handWritten
	for key, v := range in.shapes {
		if u.shapes[key], err = u.lookup(genwirePkg, reflect.TypeOf(v).Name()); err != nil {
			return nil, err
		}
	}
	g := &generator{u: u, methods: map[string][]methodConst{}}
	if err := g.services(in.services); err != nil {
		return nil, err
	}
	// Go is the block: it writes what it asks and what it answers.
	if err := g.doors("door_out", in.doorOut, func(c methodConst) *rtype { return c.args[0] }); err != nil {
		return nil, err
	}
	if err := g.doors("door_in", in.doorIn, func(c methodConst) *rtype { return c.result }); err != nil {
		return nil, err
	}
	if err := g.channels(in.channels); err != nil {
		return nil, err
	}
	for _, s := range in.streams {
		cut := strings.LastIndexByte(s.name, '.')
		t, err := u.lookup(s.name[:cut], s.name[cut+1:])
		if err != nil {
			return nil, err
		}
		r, err := u.rust(t, s.name[cut+1:])
		if err != nil {
			return nil, err
		}
		g.streams = append(g.streams, message{name: shortName(s.name), dir: s.dir, typ: r})
	}
	exprs := map[string]*rtype{}
	for _, e := range in.exprs {
		t, err := u.parse(e)
		if err != nil {
			return nil, err
		}
		if exprs[e], err = u.rust(t, "contract type "+e); err != nil {
			return nil, err
		}
	}
	u.boxRecursive()
	g.markSent()
	out, err := g.render(exprs)
	if err != nil {
		return nil, err
	}
	roots, err := goRoots(u, in)
	if err != nil {
		return nil, err
	}
	testRoots, err := testRoots(u, in)
	if err != nil {
		return nil, err
	}
	fields, err := serviceFields(reflect.TypeFor[goblock.Block](), in.services)
	if err != nil {
		return nil, err
	}
	rows := g.recordedRows()
	out.goFiles = func(hash string) (map[string]string, error) {
		return goFiles(u, goInput{
			services: in.services, fields: fields, roots: roots, testRoots: testRoots, recorded: rows, wire: in,
		}, hash)
	}
	return out, nil
}

// testRoots are the types of the test calls, which only the Go copy covers.
func testRoots(u *universe, in input) ([]types.Type, error) {
	var out []types.Type
	for _, m := range slices.Concat(in.testCalls, in.testAsks) {
		for _, v := range []any{m.Args, m.Result} {
			t, err := u.fromReflect(reflect.TypeOf(v))
			if err != nil {
				return nil, err
			}
			out = append(out, t)
		}
	}
	return out, nil
}

// goRoots are the wire types beside the bound methods' own.
func goRoots(u *universe, in input) ([]types.Type, error) {
	var out []types.Type
	var values []any
	for _, r := range in.channels {
		if r.Payload != nil {
			values = append(values, r.Payload)
		}
	}
	for _, r := range slices.Concat(in.doorOut, in.doorIn) {
		values = append(values, reflect.Zero(r.Args).Interface())
		if r.Result != nil {
			values = append(values, reflect.Zero(r.Result).Interface())
		}
	}
	for _, v := range values {
		t, err := u.fromReflect(reflect.TypeOf(v))
		if err != nil {
			return nil, err
		}
		out = append(out, t)
	}
	for _, s := range in.streams {
		cut := strings.LastIndexByte(s.name, '.')
		t, err := u.lookup(s.name[:cut], s.name[cut+1:])
		if err != nil {
			return nil, err
		}
		out = append(out, t)
	}
	for _, e := range in.exprs {
		t, err := u.parse(e)
		if err != nil {
			return nil, err
		}
		out = append(out, t)
	}
	return out, nil
}

type generator struct {
	u *universe
	// methods by module, in the order they are written.
	methods map[string][]methodConst
	events  []methodConst
	bound   []methodConst
	// streams are kept for the registry's recorded values.
	// doorRows are the doors' methods, and doorSent the door values Go writes.
	doorRows []methodConst
	doorSent []*rtype
	streams  []message
}

// markSent marks what Go writes: results, payloads, door values and stream messages to the UI.
func (g *generator) markSent() {
	for _, c := range g.bound {
		markSent(c.result)
	}
	for _, c := range g.events {
		markSent(c.result)
	}
	for _, t := range g.doorSent {
		markSent(t)
	}
	for _, s := range g.streams {
		if s.dir == "toUi" {
			markSent(s.typ)
		}
	}
}

// streamType is a stream struct as "package/path.Name" and who reads it.
type streamType struct{ name, dir string }

// message is one stream struct, sent in one direction.
type message struct {
	name, dir string
	typ       *rtype
}

func (g *generator) rust(t reflect.Type, path string) (*rtype, error) {
	gt, err := g.u.fromReflect(t)
	if err != nil {
		return nil, fmt.Errorf("%s: %w", path, err)
	}
	r, err := g.u.rust(gt, path)
	// A result or payload has no field attribute to read a nested null with.
	if err == nil && r.unreadNull() {
		return nil, refuseNull(path)
	}
	return r, err
}

var errorType = reflect.TypeFor[error]()

func (g *generator) services(services []any) error {
	methods := boundmethods.Of(services)
	sort.SliceStable(methods, func(i, j int) bool { return methods[i].FullName() < methods[j].FullName() })
	for _, m := range methods {
		// The router keeps these names away from the app.
		if strings.HasPrefix(m.Service, "Door") {
			return fmt.Errorf("%s: a bound service may not start with Door", m.FullName())
		}
		service := reflect.TypeOf(serviceInstance(services, m.Service))
		pkg := g.u.pkgs[service.Elem().PkgPath()]
		if pkg == nil {
			return fmt.Errorf("%s: package %s is not loaded", m.FullName(), service.Elem().PkgPath())
		}
		mod, err := g.u.module(pkg)
		if err != nil {
			return err
		}
		c := methodConst{name: screaming(m.FullName()), wire: m.FullName(), tuple: true}
		for i, p := range m.Params {
			t, err := g.rust(p, fmt.Sprintf("%s arg %d", m.FullName(), i))
			if err != nil {
				return err
			}
			c.args = append(c.args, t)
		}
		results := m.Results
		if len(results) > 0 && results[len(results)-1] == errorType {
			results = results[:len(results)-1]
		}
		switch len(results) {
		case 0:
		case 1:
			if c.result, err = g.rust(results[0], m.FullName()+" result"); err != nil {
				return err
			}
		default:
			return fmt.Errorf("%s: %d results are not supported", m.FullName(), len(results))
		}
		g.methods[mod] = append(g.methods[mod], c)
		g.bound = append(g.bound, c)
	}
	return nil
}

func serviceInstance(services []any, name string) any {
	for _, s := range services {
		if t := reflect.TypeOf(s); t.Elem().Name() == name {
			return s
		}
	}
	return nil
}

// doors writes one door's methods; sent picks the value of a method that Go writes.
func (g *generator) doors(mod string, rows []door.Row, sent func(methodConst) *rtype) error {
	for _, r := range rows {
		c, err := g.call(mod, r.Name, r.Args, r.Result)
		if err != nil {
			return err
		}
		g.doorRows = append(g.doorRows, c)
		g.doorSent = append(g.doorSent, sent(c))
	}
	return nil
}

// call adds the constant of one method that takes a single value; a nil result is none.
func (g *generator) call(mod, name string, args, result reflect.Type) (methodConst, error) {
	c := methodConst{name: screaming(name), wire: name}
	a, err := g.rust(args, name+" args")
	if err != nil {
		return c, err
	}
	c.args = []*rtype{a}
	if result != nil {
		if c.result, err = g.rust(result, name+" result"); err != nil {
			return c, err
		}
	}
	g.methods[mod] = append(g.methods[mod], c)
	return c, nil
}

func (g *generator) channels(rows []bridge.ChannelRow) error {
	for _, r := range rows {
		c := methodConst{name: screaming(strings.TrimPrefix(r.Name, "kira:")), wire: r.Name}
		if r.Payload != nil {
			t, err := g.rust(reflect.TypeOf(r.Payload), r.Name)
			if err != nil {
				return err
			}
			c.result = t
		}
		g.events = append(g.events, c)
	}
	sort.Slice(g.events, func(i, j int) bool { return g.events[i].name < g.events[j].name })
	for i := 1; i < len(g.events); i++ {
		if g.events[i].name == g.events[i-1].name {
			return fmt.Errorf("two channels map to %s", g.events[i].name)
		}
	}
	return nil
}

func (g *generator) render(exprs map[string]*rtype) (*output, error) {
	mods := map[string]*module{}
	mod := func(name string) *module {
		if mods[name] == nil {
			mods[name] = newModule(name)
		}
		return mods[name]
	}
	byModule := map[string][]*decl{}
	for _, d := range g.u.sorted() {
		byModule[d.module] = append(byModule[d.module], d)
	}
	for _, name := range slices.Sorted(maps.Keys(byModule)) {
		for _, d := range ordered(byModule[name]) {
			mod(name).decl(d)
		}
	}
	for _, name := range slices.Sorted(maps.Keys(g.methods)) {
		m := mod(name)
		names := map[string]bool{}
		m.body.WriteByte('\n')
		for _, c := range g.methods[name] {
			if names[c.name] {
				return nil, fmt.Errorf("module %s: two methods map to %s", name, c.name)
			}
			names[c.name] = true
			m.method(c)
		}
	}
	if len(g.events) > 0 {
		m := mod("channels")
		m.body.WriteByte('\n')
		for _, c := range g.events {
			m.channel(c)
		}
	}
	if len(g.bound) > 0 {
		methodList(mod("methods"), g.bound)
	}
	if pkg := g.u.pkgs[ipcerrPkg]; pkg != nil {
		errorCodes(mod("codes"), pkg)
	}
	if pkg := g.u.pkgs[doorPkg]; pkg != nil {
		wait := g.u.pkgs[mcpcallPkg]
		if wait == nil {
			return nil, fmt.Errorf("package %s is not loaded", mcpcallPkg)
		}
		if err := sharedConstants(mod("door"), pkg, wait); err != nil {
			return nil, err
		}
	}
	out := &output{modules: map[string]string{}}
	for name, m := range mods {
		out.modules[name] = m.source()
	}
	out.registry = g.registry(exprs)
	return out, nil
}

// methodList names every bound method, sorted as g.bound is, and the services that have them.
func methodList(m *module, bound []methodConst) {
	m.body.WriteString("\n/// Every method of the app.\npub const METHODS: &[&str] = &[\n")
	for _, c := range bound {
		fmt.Fprintf(&m.body, "    %q,\n", c.wire)
	}
	m.body.WriteString("];\n")
	services := make([]string, 0, len(bound))
	for _, c := range bound {
		service, _, _ := strings.Cut(c.wire, ".")
		services = append(services, service)
	}
	slices.Sort(services)
	m.body.WriteString("\n/// The services the Go program serves: the data half of the app.\npub const DATA_SERVICES: &[&str] = &[\n")
	for _, service := range slices.Compact(services) {
		fmt.Fprintf(&m.body, "    %q,\n", service)
	}
	m.body.WriteString("];\n")
}

// errorCodes writes each ipcerr.Code of pkg as a constant named after its value.
func errorCodes(m *module, pkg *types.Package) {
	m.body.WriteByte('\n')
	// Names are sorted, so the output is stable.
	for _, name := range pkg.Scope().Names() {
		c, ok := pkg.Scope().Lookup(name).(*types.Const)
		if !ok {
			continue
		}
		if t, ok := c.Type().(*types.Named); !ok || t.Obj().Name() != "Code" || t.Obj().Pkg() != pkg {
			continue
		}
		value := constant.StringVal(c.Val())
		fmt.Fprintf(&m.body, "pub const %s: &str = %q;\n", strings.TrimPrefix(value, "E_"), value)
	}
}

// sharedConstants writes the untyped exported constants of door, channel names apart since the
// channels module has them, and how long an agent's call waits for the user.
func sharedConstants(m *module, door, mcpcall *types.Package) error {
	m.body.WriteByte('\n')
	var approvals []string
	// Names are sorted, so the output is stable.
	for _, name := range door.Scope().Names() {
		c, ok := door.Scope().Lookup(name).(*types.Const)
		if !ok || !c.Exported() || strings.HasPrefix(name, "Channel") {
			continue
		}
		t, ok := c.Type().(*types.Basic)
		if !ok {
			continue
		}
		switch {
		case t.Info()&types.IsString != 0:
			if strings.HasPrefix(name, "Approval") {
				approvals = append(approvals, screaming(name))
			}
			fmt.Fprintf(&m.body, "pub const %s: &str = %q;\n", screaming(name), constant.StringVal(c.Val()))
		case t.Info()&types.IsInteger != 0:
			fmt.Fprintf(&m.body, "pub const %s: u64 = %s;\n", screaming(name), c.Val().ExactString())
		default:
			return fmt.Errorf("door.%s: no Rust constant for %s", name, t)
		}
	}
	fmt.Fprintf(&m.body, "/// Every approval kind of the door.\npub const APPROVAL_KINDS: [&str; %d] = [%s];\n",
		len(approvals), strings.Join(approvals, ", "))
	answer, ok := mcpcall.Scope().Lookup("AnswerWait").(*types.Const)
	if !ok {
		return errors.New("mcpcall.AnswerWait is gone")
	}
	wait, _ := constant.Int64Val(answer.Val())
	fmt.Fprintf(&m.body, "pub const ANSWER_WAIT: std::time::Duration = std::time::Duration::from_secs(%d);\n",
		wait/int64(time.Second))
	return nil
}

// registry lists a strict decoder for every method, channel and contract type.
func (g *generator) registry(exprs map[string]*rtype) string {
	m := newModule("registry")
	decoder := func(t *rtype) string { return "rt::<" + m.expr(t) + ">" }
	var methods strings.Builder
	for _, c := range g.bound {
		args := "NoArgs"
		switch len(c.args) {
		case 0:
			m.crate["NoArgs"] = true
		case 1:
			args = m.expr(c.args[0])
		default:
			parts := make([]string, len(c.args))
			for i, a := range c.args {
				parts[i] = m.expr(a)
			}
			args = "(" + strings.Join(parts, ", ") + ")"
		}
		fmt.Fprintf(&methods, "    (%q, rt::<%s>, %s),\n", c.wire, args, decoder(c.result))
	}
	var channels strings.Builder
	for _, c := range g.events {
		fmt.Fprintf(&channels, "    (%q, %s),\n", c.wire, decoder(c.result))
	}
	var types strings.Builder
	for _, e := range slices.Sorted(maps.Keys(exprs)) {
		fmt.Fprintf(&types, "    (%q, %s),\n", e, decoder(exprs[e]))
	}
	recorded := g.recorded(m)
	var out strings.Builder
	out.WriteString(header + "\n")
	for _, u := range sortedKeys(m.std) {
		fmt.Fprintf(&out, "use %s;\n", u)
	}
	// The registry is outside the crate, so its paths start at the crate name.
	imports := sortedKeys(m.sibling)
	imports = append(imports, sortedKeys(m.crate)...)
	slices.Sort(imports)
	if len(imports) > 0 {
		fmt.Fprintf(&out, "use kira_wire::{%s};\n", strings.Join(imports, ", "))
	}
	out.WriteString("\nuse super::{Decoder, rt};\n\n")
	fmt.Fprintf(&out, "pub(super) const METHODS: &[(&str, Decoder, Decoder)] = &[\n%s];\n\n", methods.String())
	fmt.Fprintf(&out, "pub(super) const CHANNELS: &[(&str, Decoder)] = &[\n%s];\n\n", channels.String())
	fmt.Fprintf(&out, "pub(super) const TYPES: &[(&str, Decoder)] = &[\n%s];\n\n", types.String())
	out.WriteString("/// Every message and direction that carries data: recorded file, name, direction, decoder.\n")
	fmt.Fprintf(&out, "pub(super) const RECORDED: &[(&str, &str, &str, Decoder)] = &[\n%s];\n", recorded)
	return out.String()
}

// recordedRow is one message and direction that carries data.
type recordedRow struct {
	file, name, dir string
	types           []*rtype
	// tuple marks a bound method's arguments, recorded as the whole array.
	tuple bool
}

func (g *generator) recordedRows() []recordedRow {
	var out []recordedRow
	row := func(file, name, dir string, t *rtype) {
		out = append(out, recordedRow{file: file, name: name, dir: dir, types: []*rtype{t}})
	}
	for _, c := range g.bound {
		service, _, _ := strings.Cut(c.wire, ".")
		if len(c.args) > 0 {
			out = append(out, recordedRow{file: service + ".json", name: c.wire, dir: "args", types: c.args, tuple: true})
		}
		// An empty struct result is still a value Go sends.
		if c.result != nil {
			row(service+".json", c.wire, "result", c.result)
		}
	}
	for _, c := range g.events {
		if carries(c.result) {
			row("events.json", c.wire, "payload", c.result)
		}
	}
	for _, c := range g.doorRows {
		// A method without a result is a notice: its argument is the payload of its channel.
		dir := "args"
		if c.result == nil {
			dir = "payload"
		}
		if carries(c.args[0]) {
			row(doorsFile, c.wire, dir, c.args[0])
		}
		if carries(c.result) {
			row(doorsFile, c.wire, "result", c.result)
		}
	}
	for _, s := range g.streams {
		row("streams.json", s.name, s.dir, s.typ)
	}
	return out
}

// recorded lists the rows of RECORDED, in the layout cmd/wirerecord writes.
func (g *generator) recorded(m *module) string {
	var out strings.Builder
	for _, r := range g.recordedRows() {
		parts := make([]string, len(r.types))
		for i, t := range r.types {
			parts[i] = m.expr(t)
		}
		expr := parts[0]
		if r.tuple {
			// One argument is a tuple of one.
			expr = strings.Join(parts, ", ")
			if len(parts) == 1 {
				expr += ","
			}
			expr = "(" + expr + ")"
		}
		fmt.Fprintf(&out, "    (%q, %q, %q, rt::<%s>),\n", r.file, r.name, r.dir, expr)
	}
	return out.String()
}

// carries says whether a payload or host message holds anything: an empty struct does not.
func carries(t *rtype) bool {
	switch {
	case t == nil:
		return false
	case t.kind == kindCrate:
		return t.name != "Empty"
	case t.kind == kindDecl && t.decl.kind == declStruct:
		return len(t.decl.fields) > 0
	}
	return true
}

// shortName is "package.Type" of a "path/package.Type" key.
func shortName(key string) string { return key[strings.LastIndexByte(key, '/')+1:] }

// rustfmt formats one file with the workspace's pinned toolchain.
func rustfmt(workspace, source string) (string, error) {
	var out bytes.Buffer
	exit, err := procgroup.RunSession(context.Background(),
		[]string{"rustfmt", "--edition", "2024", "--emit", "stdout", "--quiet"},
		procgroup.Opts{
			Dir: workspace, Stdin: strings.NewReader(source), Stdout: &out, Stderr: os.Stderr,
			Timeout: rustfmtTimeout, Grace: time.Second,
		})
	switch {
	case err != nil:
		return "", fmt.Errorf("rustfmt: %w", err)
	case exit.Code != 0 || exit.TimedOut || exit.Incomplete:
		return "", fmt.Errorf("rustfmt: exit %d, timed out %t, output incomplete %t", exit.Code, exit.TimedOut, exit.Incomplete)
	}
	return out.String(), nil
}

// schemaHash covers the generated type listing and both FlatBuffers schemas.
func schemaHash(out *output, schemas ...[]byte) string {
	h := sha256.New()
	for _, name := range slices.Sorted(maps.Keys(out.modules)) {
		fmt.Fprintf(h, "%s\n%s", name, out.modules[name])
	}
	for _, s := range schemas {
		h.Write(s)
	}
	return hex.EncodeToString(h.Sum(nil))
}
