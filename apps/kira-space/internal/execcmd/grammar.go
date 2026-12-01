package execcmd

import (
	"slices"
	"strings"
)

// Grammar renders every renderer table as compact text, one line per binary, sorted by name.
func Grammar() string {
	names := make([]string, 0, len(Renderers))
	for n := range Renderers {
		names = append(names, n)
	}
	slices.Sort(names)
	lines := make([]string, len(names))
	for i, n := range names {
		lines[i] = GrammarLine(n)
	}
	return strings.Join(lines, "\n")
}

// GrammarLine renders one binary's table, empty for an unknown binary.
func GrammarLine(binary string) string {
	r, ok := Renderers[binary]
	if !ok {
		return ""
	}
	var b strings.Builder
	b.WriteString(r.Binary)
	for _, g := range r.Global {
		f, _ := r.flag(g)
		if g == "context" {
			b.WriteString(" " + f.display())
			continue
		}
		b.WriteString(" [" + f.display() + "]")
	}
	if len(r.Verbs) == 0 {
		for _, f := range r.Flags {
			if f.Hide {
				continue
			}
			b.WriteString(" [" + f.display() + "]")
		}
	}
	for _, eff := range []Effect{Read, Write, Destructive} {
		var parts []string
		for _, v := range r.Verbs {
			if v.Effect != eff {
				continue
			}
			p := strings.Join(v.Names, "|")
			if len(v.Subs) > 0 {
				p += " " + strings.Join(v.Subs, "|")
			}
			if v.Args != "" {
				p += " " + v.Args
			}
			for _, fl := range v.Flags {
				if f, ok := r.flag(fl); ok && !f.Hide {
					p += " [" + f.display() + "]"
				}
			}
			parts = append(parts, p)
		}
		if len(parts) > 0 {
			b.WriteString(" " + string(eff) + ": " + strings.Join(parts, "; ") + ".")
		}
	}
	if r.Note != "" {
		b.WriteString(" " + r.Note + ".")
	}
	return b.String()
}

// Error is the one refusal text agents see: grammar refusals add the binary's grammar and the
// outsideSubset hint; reduction refusals state only the reason.
func (r *Refusal) Error() string {
	if !r.Escapable {
		return r.Msg
	}
	supported := GrammarLine(r.Binary)
	if supported == "" {
		supported = strings.ReplaceAll(Grammar(), "\n", " | ")
	}
	return "exec refused: " + r.Msg + ". Supported: " + supported + " Pass outsideSubset:true to ask the owner for this exact command."
}
