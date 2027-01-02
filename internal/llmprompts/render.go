package llmprompts

import (
	"bytes"
	"fmt"
	"log/slog"
	"reflect"
	"strings"
	"text/template"
	"text/template/parse"
)

// Text is a Go text/template: an entry without variables and without {{template}} in its default is
// literal and never parsed.

var funcs = template.FuncMap{
	// inc is 1-based numbering for {{range $i, ...}}.
	"inc":  func(i int) int { return i + 1 },
	"join": strings.Join,
}

// textFunc returns the text to use for an entry while one render runs.
type textFunc func(ID) string

func defaultText(id ID) string { return mustEntry(id).Default }

func sourceText(src Source) textFunc { return func(id ID) string { return src.Resolve(id).Text } }

// Render renders entry id for v against src, v being the entry's vars type; a failing override
// falls back to the default.
func Render(src Source, id ID, v any) string {
	e := mustEntry(id)
	if t := reflect.TypeOf(v); t != e.varsType {
		panic(fmt.Sprintf("llmprompts: %s wants vars %s, got %v", e.ID, e.varsType, t))
	}
	r := src.Resolve(id)
	if e.literal {
		return r.Text
	}
	out, err := renderWith(e, sourceText(src), v)
	if err == nil {
		return out
	}
	slog.Warn("llmprompts: override render failed, using default", "scope", "llmprompts", "id", string(id), "err", err)
	out, err = renderWith(e, defaultText, v)
	if err != nil {
		slog.Error("llmprompts: default render failed", "scope", "llmprompts", "id", string(id), "err", err)
		return ""
	}
	return out
}

func renderWith(e *entry, text textFunc, v any) (string, error) {
	t, err := parseSet(e.ID, text)
	if err != nil {
		return "", err
	}
	var buf bytes.Buffer
	if err := t.Execute(&buf, v); err != nil {
		return "", err
	}
	return buf.String(), nil
}

// parseSet parses root with every entry it includes.
func parseSet(root ID, text textFunc) (*template.Template, error) {
	t, err := template.New(string(root)).Funcs(funcs).Parse(text(root))
	if err != nil {
		return nil, err
	}
	seen := map[ID]bool{root: true}
	queue := []*template.Template{t}
	for len(queue) > 0 {
		cur := queue[0]
		queue = queue[1:]
		for _, name := range includes(cur.Tree) {
			id := ID(name)
			if seen[id] {
				continue
			}
			seen[id] = true
			if _, ok := byID[id]; !ok {
				return nil, fmt.Errorf("template %q: no such prompt", name)
			}
			inc, err := t.New(name).Parse(text(id))
			if err != nil {
				return nil, err
			}
			queue = append(queue, inc)
		}
	}
	return t, nil
}

// directIncludes is the entries of ids that text names with {{template}}; none when it does not
// parse.
func directIncludes(ids map[ID]*entry, text string) []ID {
	t, err := template.New("").Funcs(funcs).Parse(text)
	if err != nil {
		return nil
	}
	var out []ID
	for _, n := range includes(t.Tree) {
		if _, ok := ids[ID(n)]; ok {
			out = append(out, ID(n))
		}
	}
	return out
}

func includes(tr *parse.Tree) []string {
	var out []string
	if tr == nil || tr.Root == nil {
		return nil
	}
	walk(tr.Root, func(n parse.Node) {
		if tn, ok := n.(*parse.TemplateNode); ok {
			out = append(out, tn.Name)
		}
	})
	return out
}

func walk(n parse.Node, visit func(parse.Node)) {
	if n == nil || reflect.ValueOf(n).IsNil() {
		return
	}
	visit(n)
	switch x := n.(type) {
	case *parse.ListNode:
		for _, c := range x.Nodes {
			walk(c, visit)
		}
	case *parse.IfNode:
		walkBranch(&x.BranchNode, visit)
	case *parse.RangeNode:
		walkBranch(&x.BranchNode, visit)
	case *parse.WithNode:
		walkBranch(&x.BranchNode, visit)
	}
}

// walkBranch follows the lists only: {{template}} stands in a list, never in a pipeline.
func walkBranch(b *parse.BranchNode, visit func(parse.Node)) {
	walk(b.List, visit)
	walk(b.ElseList, visit)
}
