package wirerecord

import (
	"bytes"
	"encoding/json"
	"fmt"
	"go/ast"
	"go/parser"
	"go/printer"
	"go/token"
	"os"
	"path/filepath"
	"reflect"
	"slices"
	"sort"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/internal/boundmethods"
)

const (
	module    = "github.com/kirathecat/kira-studio/"
	reportPkg = module + "internal/wirereport"
	// entryFile exists only in the overlay.
	entryFile = "internal/wirereport/overlay.go"
)

// hooks are inserted at the top of a function that carries stream messages or events.
var hooks = []struct{ file, fn, code string }{
	{"apps/kira-space/internal/bridge/channeltypes/check.go", "check", "wirereport.Event(name, data)"},
	{"apps/kira-space/internal/adapterhost/dataframe.go", "HandleDataFrame", "wirereport.EngineFrame(frame)"},
	{"apps/kira-space/internal/adapterhost/dataframe.go", "decodeAndValidate", "defer func() { wirereport.Payload(*out) }()"},
	{"apps/kira-space/internal/graphplane/plane.go", "handle", "wirereport.GraphIn(raw)"},
	{"apps/kira-space/internal/graphplane/plane.go", "enqueue", "wirereport.GraphOut(b)"},
}

type edit struct {
	start, end int
	text       string
}

type source struct {
	src   []byte
	file  *ast.File
	fset  *token.FileSet
	edits []edit
	tail  strings.Builder
}

func (s *source) offset(p token.Pos) int { return s.fset.Position(p).Offset }

func (s *source) text(n ast.Node) string {
	var b bytes.Buffer
	if err := printer.Fprint(&b, s.fset, n); err != nil {
		panic(err)
	}
	return b.String()
}

func (s *source) render() []byte {
	at := s.offset(s.file.Name.End())
	s.edits = append(s.edits, edit{at, at, "\n\nimport wirereport " + fmt.Sprintf("%q", reportPkg)})
	sort.SliceStable(s.edits, func(i, j int) bool { return s.edits[i].start > s.edits[j].start })
	out := slices.Clone(s.src)
	for _, e := range s.edits {
		out = slices.Concat(out[:e.start], []byte(e.text), out[e.end:])
	}
	return append(out, s.tail.String()...)
}

type rewriter struct {
	t     *testing.T
	root  string
	files map[string]*source
	// wrapped is the bound method each rewritten declaration reports as.
	wrapped map[string]string
}

func (r *rewriter) load(rel string) *source {
	if s, ok := r.files[rel]; ok {
		return s
	}
	path := filepath.Join(r.root, rel)
	src, err := os.ReadFile(path)
	if err != nil {
		r.t.Fatal(err)
	}
	fset := token.NewFileSet()
	f, err := parser.ParseFile(fset, path, src, parser.ParseComments)
	if err != nil {
		r.t.Fatal(err)
	}
	s := &source{src: src, file: f, fset: fset}
	r.files[rel] = s
	return s
}

func (r *rewriter) hook() {
	for _, h := range hooks {
		s := r.load(h.file)
		found := 0
		for _, d := range s.file.Decls {
			if fd, ok := d.(*ast.FuncDecl); ok && fd.Name.Name == h.fn {
				at := s.offset(fd.Body.Lbrace) + 1
				s.edits = append(s.edits, edit{at, at, "\n\t" + h.code + "\n"})
				found++
			}
		}
		if found != 1 {
			r.t.Fatalf("%s: %d functions named %s, want 1", h.file, found, h.fn)
		}
	}
}

// receiverName is the type a method is declared on.
func receiverName(fd *ast.FuncDecl) string {
	if fd.Recv == nil || len(fd.Recv.List) != 1 {
		return ""
	}
	t := fd.Recv.List[0].Type
	if star, ok := t.(*ast.StarExpr); ok {
		t = star.X
	}
	if id, ok := t.(*ast.Ident); ok {
		return id.Name
	}
	return ""
}

// method renames the declaration of m and appends a wrapper under the old name that reports the
// arguments at entry and the results at return.
func (r *rewriter) method(m boundmethods.Method, recv reflect.Type) {
	if !r.declared(m, recv) {
		r.t.Fatalf("%s: no declaration found, so it cannot be recorded", m.FullName())
	}
}

// declared follows embedded fields to the type that declares a promoted method.
func (r *rewriter) declared(m boundmethods.Method, recv reflect.Type) bool {
	elem := recv
	if elem.Kind() == reflect.Pointer {
		elem = elem.Elem()
	}
	dir := strings.TrimPrefix(elem.PkgPath(), module)
	entries, err := os.ReadDir(filepath.Join(r.root, dir))
	if err != nil {
		r.t.Fatal(err)
	}
	for _, e := range entries {
		if !strings.HasSuffix(e.Name(), ".go") || strings.HasSuffix(e.Name(), "_test.go") {
			continue
		}
		s := r.load(filepath.Join(dir, e.Name()))
		for _, d := range s.file.Decls {
			fd, ok := d.(*ast.FuncDecl)
			if !ok || fd.Name.Name != m.Name || receiverName(fd) != elem.Name() {
				continue
			}
			decl := elem.PkgPath() + "." + elem.Name() + "." + m.Name
			if other, taken := r.wrapped[decl]; taken {
				r.t.Fatalf("%s and %s share one declaration", other, m.FullName())
			}
			r.wrapped[decl] = m.FullName()
			r.wrap(s, fd, m)
			return true
		}
	}
	for i := range elem.NumField() {
		f := elem.Field(i)
		if !f.Anonymous {
			continue
		}
		if _, ok := f.Type.MethodByName(m.Name); ok {
			return r.declared(m, f.Type)
		}
	}
	return false
}

func (r *rewriter) wrap(s *source, fd *ast.FuncDecl, m boundmethods.Method) {
	inner := "wr" + m.Name
	s.edits = append(s.edits, edit{s.offset(fd.Name.Pos()), s.offset(fd.Name.End()), inner})

	var params, passed, recorded []string
	for _, field := range fd.Type.Params.List {
		for range max(len(field.Names), 1) {
			name := fmt.Sprintf("p%d", len(params))
			params = append(params, name+" "+s.text(field.Type))
			pass := name
			if _, variadic := field.Type.(*ast.Ellipsis); variadic {
				pass += "..."
			}
			passed = append(passed, pass)
			if !m.Context || len(params) > 1 {
				recorded = append(recorded, name)
			}
		}
	}
	var results, got, values []string
	errName := "nil"
	if fd.Type.Results != nil {
		for _, field := range fd.Type.Results.List {
			for range max(len(field.Names), 1) {
				i := len(results)
				name := fmt.Sprintf("r%d", i)
				results = append(results, s.text(field.Type))
				got = append(got, name)
				if m.Results[i] == reflect.TypeFor[error]() {
					errName = name
				} else {
					values = append(values, name)
				}
			}
		}
	}

	w := &s.tail
	fmt.Fprintf(w, "\nfunc (wrs %s) %s(%s) (%s) {\n", s.text(fd.Recv.List[0].Type), m.Name,
		strings.Join(params, ", "), strings.Join(results, ", "))
	fmt.Fprintf(w, "\twrc := wirereport.Call(%s)\n",
		strings.Join(append([]string{fmt.Sprintf("%q", m.FullName())}, recorded...), ", "))
	call := fmt.Sprintf("wrs.%s(%s)", inner, strings.Join(passed, ", "))
	ret := strings.Join(append([]string{errName}, values...), ", ")
	if len(got) == 0 {
		fmt.Fprintf(w, "\t%s\n\twrc.Return(%s)\n}\n", call, ret)
		return
	}
	lhs := strings.Join(got, ", ")
	fmt.Fprintf(w, "\t%s := %s\n\twrc.Return(%s)\n\treturn %s\n}\n", lhs, call, ret, lhs)
}

// writeOverlay writes the rewritten files under dir and returns the overlay file go test reads.
func writeOverlay(t *testing.T, root, dir string, methods []boundmethods.Method, receivers map[string]reflect.Type) string {
	t.Helper()
	r := &rewriter{t: t, root: root, files: map[string]*source{}, wrapped: map[string]string{}}
	r.hook()
	for _, m := range methods {
		r.method(m, receivers[m.Service])
	}
	replace := map[string]string{}
	add := func(rel string, content []byte) {
		out := filepath.Join(dir, fmt.Sprintf("%d_%s", len(replace), filepath.Base(rel)))
		if err := os.WriteFile(out, content, 0o600); err != nil {
			t.Fatal(err)
		}
		replace[filepath.Join(root, rel)] = out
	}
	entry, err := os.ReadFile("testdata/overlay.go.tmpl")
	if err != nil {
		t.Fatal(err)
	}
	add(entryFile, entry)
	for rel, s := range r.files {
		if len(s.edits) > 0 {
			add(rel, s.render())
		}
	}
	b, err := json.Marshal(map[string]any{"Replace": replace})
	if err != nil {
		t.Fatal(err)
	}
	overlay := filepath.Join(dir, "overlay.json")
	if err := os.WriteFile(overlay, b, 0o600); err != nil {
		t.Fatal(err)
	}
	return overlay
}
