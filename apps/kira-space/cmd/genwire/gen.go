package main

import (
	"bytes"
	"context"
	"crypto/sha256"
	"encoding/hex"
	"fmt"
	"maps"
	"os"
	"reflect"
	"slices"
	"sort"
	"strings"
	"time"

	"github.com/wailsapp/wails/v3/pkg/application"
	"golang.org/x/tools/go/packages"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/channeltypes"
	"github.com/kirathecat/kira-studio/internal/boundmethods"
	"github.com/kirathecat/kira-studio/internal/procgroup"
	"github.com/kirathecat/kira-studio/internal/sidecar/hostcall"
)

const rustfmtTimeout = time.Minute

// input is what the generated types cover.
type input struct {
	services []application.Service
	channels []channeltypes.Row
	// hostCalls are the calls to the shell, hostReports the other host-lane values.
	hostCalls   []hostcall.Method
	hostReports []any
	// streams names the JSON structs of the two stream protocols as "package/path.Name".
	streams []string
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
	if err := g.hostCalls(in.hostCalls, in.hostReports); err != nil {
		return nil, err
	}
	if err := g.channels(in.channels); err != nil {
		return nil, err
	}
	for _, s := range in.streams {
		cut := strings.LastIndexByte(s, '.')
		t, err := u.lookup(s[:cut], s[cut+1:])
		if err != nil {
			return nil, err
		}
		if _, err := u.rust(t, s[cut+1:]); err != nil {
			return nil, err
		}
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
	return g.render(exprs)
}

type generator struct {
	u *universe
	// methods by module, in the order they are written.
	methods map[string][]methodConst
	events  []methodConst
	bound   []methodConst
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

func (g *generator) services(services []application.Service) error {
	methods := boundmethods.Of(services)
	sort.SliceStable(methods, func(i, j int) bool { return methods[i].FullName() < methods[j].FullName() })
	for _, m := range methods {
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

func serviceInstance(services []application.Service, name string) any {
	for _, s := range services {
		if t := reflect.TypeOf(s.Instance()); t.Elem().Name() == name {
			return s.Instance()
		}
	}
	return nil
}

func (g *generator) hostCalls(calls []hostcall.Method, reports []any) error {
	const mod = "hostcall"
	for _, v := range reports {
		if _, err := g.rust(reflect.TypeOf(v), mod+" report"); err != nil {
			return err
		}
	}
	for _, m := range calls {
		args, err := g.rust(reflect.TypeOf(m.Args), m.Name+" args")
		if err != nil {
			return err
		}
		result, err := g.rust(reflect.TypeOf(m.Result), m.Name+" result")
		if err != nil {
			return err
		}
		c := methodConst{name: screaming(m.Name), wire: m.Name, args: []*rtype{args}, result: result}
		g.methods[mod] = append(g.methods[mod], c)
	}
	return nil
}

func (g *generator) channels(rows []channeltypes.Row) error {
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
	out := &output{modules: map[string]string{}}
	for name, m := range mods {
		out.modules[name] = m.source()
	}
	out.registry = g.registry(exprs)
	return out, nil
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
	fmt.Fprintf(&out, "pub(super) const TYPES: &[(&str, Decoder)] = &[\n%s];\n", types.String())
	return out.String()
}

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
