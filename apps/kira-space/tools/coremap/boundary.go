package main

import (
	"regexp"
	"slices"
	"sort"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/tools/coremap/areas"
)

// shared are the helpers both sides of a cut keep, so a call into one crosses nothing. Entries are
// prefixes of a function or type name; "@" stands for apps/kira-space/internal/.
var shared = strings.Fields(
	"internal/fileservice internal/filelock internal/embedded internal/fswatch internal/configfs internal/sqlb internal/sqlitex " +
		"internal/kiraschema internal/appstorage internal/notify internal/procgroup internal/procroots internal/toolexec " +
		"internal/loginshell internal/linewriter internal/mcphttp internal/mcpcall internal/appevent.New internal/appevent.Coalescer " +
		"internal/kirapaths internal/drainread internal/termtext internal/ids internal/ipcerr internal/jsonx internal/kiratime " +
		"internal/bytelru internal/lenframe internal/credshape internal/palette internal/textloss internal/tokenauth " +
		"internal/localsock internal/runoutcome internal/logging internal/boundmethods internal/ptyfile internal/llmprompts " +
		"internal/secrets @mcpauth @config @buildinfo @cliprobe @gitpath @filetypes @storage/model packages/")

var (
	sharedHelpers = regexp.MustCompile(`storage/repos\.[a-z]|bridge\.(edit|isEdit)|secrets\.(\*?Masker|NewMasker)|secrets\.Masker`)
	typeArgs      = regexp.MustCompile(`\[.*?\]+`)
	providers     = []struct {
		re *regexp.Regexp
		to string
	}{
		{regexp.MustCompile(`\(\*?github.com/kirathecat/kira-studio/internal/harness/(claude|opencode)\.Provider\)`), "(harness.Provider)"},
		{regexp.MustCompile(`\(\*?github.com/kirathecat/kira-studio/apps/kira-space/internal/githost/(azure|github)\.Provider\)`), "(githost.Provider)"},
		{regexp.MustCompile(`\(\*?github.com/kirathecat/kira-studio/apps/kira-space/internal/agentrunner\.(Fleet|Host)\)`), "(agentrunner.Host)"},
	}
)

func isShared(name string) bool {
	s := strings.TrimLeft(strings.TrimLeft(name, "(*"), "(")
	if strings.Contains(s, "appevent.Coalescer") || strings.Contains(s, "appevent.NewCoal") {
		return true
	}
	for _, entry := range shared {
		l := areas.ModulePath + strings.Replace(entry, "@", areas.AppPrefix, 1)
		if !strings.HasPrefix(s, l) {
			continue
		}
		if len(s) == len(l) || strings.ContainsRune("./)", rune(s[len(l)])) || strings.HasSuffix(l, "/") || strings.HasSuffix(l, "New") {
			return true
		}
	}
	return sharedHelpers.MatchString(s)
}

// shortName drops type arguments and the module prefix, and joins the implementations of one seam.
func shortName(f string) string {
	f = typeArgs.ReplaceAllString(f, "")
	for _, p := range providers {
		f = p.re.ReplaceAllString(f, p.to)
	}
	return strings.Replace(strings.ReplaceAll(f, areas.ModulePath, ""), areas.AppPrefix, "@", 1)
}

type pair struct{ from, to string }

type typeRef struct{ pkg, name string }

type links struct {
	calls map[pair]map[string]bool
	types map[pair]map[typeRef]bool
}

// linksOf groups the calls and the type uses of the programs by pair of areas.
func linksOf(areaOf *areas.Map, g *graph) links {
	l := links{calls: map[pair]map[string]bool{}, types: map[pair]map[typeRef]bool{}}
	for _, e := range g.edges {
		if e.FromFile == "" || e.ToFile == "" || e.Mode == "funcval" || (e.Mode == "iface" && !strings.HasPrefix(e.Iface, areas.ModulePath)) {
			continue
		}
		k := pair{areaOf.File(e.FromFile), areaOf.File(e.ToFile)}
		if k.from == k.to {
			continue
		}
		if l.calls[k] == nil {
			l.calls[k] = map[string]bool{}
		}
		l.calls[k][e.ToFn] = true
	}
	for _, r := range g.refs {
		k := pair{areaOf.File(r.FromFile), areaOf.File(r.ToFile)}
		if k.from == k.to || (r.Kind != "type" && r.Kind != "iface") {
			continue
		}
		if l.types[k] == nil {
			l.types[k] = map[typeRef]bool{}
		}
		l.types[k][typeRef{r.To, r.Name}] = true
	}
	return l
}

// direction is what crosses a cut one way: the functions by "from->to", and the types.
type direction struct {
	Functions int                 `json:"functions"`
	Types     int                 `json:"types"`
	ByPair    map[string][]string `json:"byPair"`
}

type cut struct {
	Out direction `json:"out"`
	In  direction `json:"in"`
}

// crossing counts what goes over the line around the given areas. Wiring calls happen at the
// composition root, so they are no runtime interface; utilities and tests cross nothing.
func (l links) crossing(inside []string) cut {
	return cut{Out: l.side(inside, true), In: l.side(inside, false)}
}

// crosses reports whether a use of k goes the asked way over the line around inside.
func crosses(k pair, inside []string, out bool) bool {
	skip := func(a string) bool { return a == areas.Testing || a == areas.Util }
	from := slices.Contains(inside, k.from)
	return !skip(k.from) && !skip(k.to) && from != slices.Contains(inside, k.to) && from == out
}

func (l links) side(inside []string, out bool) direction {
	d := direction{ByPair: map[string][]string{}}
	all := map[string]bool{}
	for k, fns := range l.calls {
		if !crosses(k, inside, out) || k.from == areas.Wiring {
			continue
		}
		if names := unshared(fns); len(names) > 0 {
			d.ByPair[k.from+"->"+k.to] = names
			for _, n := range names {
				all[n] = true
			}
		}
	}
	d.Functions, d.Types = len(all), len(l.typesAcross(inside, out))
	return d
}

func unshared(fns map[string]bool) []string {
	var names []string
	for fn := range fns {
		if !isShared(fn) {
			names = append(names, shortName(fn))
		}
	}
	sort.Strings(names)
	return slices.Compact(names)
}

func (l links) typesAcross(inside []string, out bool) map[typeRef]bool {
	types := map[typeRef]bool{}
	for k, refs := range l.types {
		if !crosses(k, inside, out) || k.from == areas.Wiring || k.to == areas.Wiring {
			continue
		}
		for t := range refs {
			if !isShared(t.pkg+"."+t.name) || strings.Contains(t.pkg, "storage/model") {
				types[t] = true
			}
		}
	}
	return types
}

// matrix is "functions/types" for every pair of areas the programs link.
func (l links) matrix() map[string]string {
	out := map[string]string{}
	keys := map[pair]bool{}
	for k := range l.calls {
		keys[k] = true
	}
	for k := range l.types {
		keys[k] = true
	}
	for k := range keys {
		if k.from != areas.Testing && k.to != areas.Testing {
			out[k.from+"->"+k.to] = itoa(len(l.calls[k])) + "/" + itoa(len(l.types[k]))
		}
	}
	return out
}
