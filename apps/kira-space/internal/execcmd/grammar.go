package execcmd

import (
	"slices"
	"strings"
)

// Grammar renders every renderer table as compact text, one line per binary, sorted by name.
func Grammar() string {
	es := Entries()
	lines := make([]string, len(es))
	for i, e := range es {
		lines[i] = GrammarLine(e.Binary)
	}
	return strings.Join(lines, "\n")
}

// GrammarLine renders one binary's table compactly, empty for an unknown binary. Every flag a table
// accepts is in it.
func GrammarLine(binary string) string {
	e, ok := Lookup(binary)
	if !ok {
		return ""
	}
	r := e.Renderer
	var b strings.Builder
	b.WriteString(r.Binary)
	for _, g := range r.Global {
		f, _ := r.flag(g)
		if g == "context" || g == "repo" {
			b.WriteString(" " + f.display())
			continue
		}
		b.WriteString(" [" + f.display() + "]")
	}
	if len(r.Verbs) == 0 {
		for _, f := range r.Flags {
			b.WriteString(" " + optional(f))
		}
	}
	for _, eff := range []Effect{Read, Write, Destructive} {
		if parts := grammarVerbs(r, eff); len(parts) > 0 {
			b.WriteString(" " + string(eff) + ": " + strings.Join(parts, "; ") + ".")
		}
	}
	if r.Note != "" {
		b.WriteString(" " + r.Note + ".")
	}
	return b.String()
}

// optional renders an optional flag: `[-l K=V]...` when it repeats.
func optional(f Flag) string {
	s := "[" + f.display() + "]"
	if f.Repeat {
		s += "..."
	}
	return s
}

// grammarVerbs renders each verb of effect eff: required groups bare, optional flags in brackets.
func grammarVerbs(r Renderer, eff Effect) []string {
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
		needed := map[string]bool{}
		for _, group := range v.Need {
			var fs []string
			for _, long := range group {
				needed[long] = true
				f, _ := r.flag(long)
				fs = append(fs, f.display())
			}
			if len(fs) == 1 {
				p += " " + fs[0]
			} else {
				p += " (" + strings.Join(fs, " | ") + ")"
			}
		}
		for _, fl := range v.Flags {
			if f, ok := r.flag(fl); ok && !needed[fl] && !slices.Contains(r.Global, fl) {
				p += " " + optional(f)
			}
		}
		parts = append(parts, p)
	}
	return parts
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
	return "exec refused: " + r.Msg + ". Supported: " + supported + " Rewrite it in this grammar; only if no form can do the job, pass outsideSubset:true and say why in intent."
}
