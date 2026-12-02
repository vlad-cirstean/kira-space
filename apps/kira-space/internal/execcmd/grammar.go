package execcmd

import "strings"

// Grammar renders every renderer table as compact text, one line per binary, sorted by name.
func Grammar() string {
	es := Entries()
	lines := make([]string, len(es))
	for i, e := range es {
		lines[i] = GrammarLine(e.Binary)
	}
	return strings.Join(lines, "\n")
}

// GrammarLine renders one binary's table compactly (Hide flags left out), empty for an unknown binary.
func GrammarLine(binary string) string { return grammarLine(binary, false) }

// grammarLine renders one binary's table; full adds the Hide flags, which a refusal shows.
func grammarLine(binary string, full bool) string {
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
			if f.Hide && !full {
				continue
			}
			b.WriteString(" [" + f.display() + "]")
		}
	}
	for _, eff := range []Effect{Read, Write, Destructive} {
		if parts := grammarVerbs(r, eff, full); len(parts) > 0 {
			b.WriteString(" " + string(eff) + ": " + strings.Join(parts, "; ") + ".")
		}
	}
	if r.Note != "" {
		b.WriteString(" " + r.Note + ".")
	}
	return b.String()
}

// grammarVerbs renders each verb of effect eff.
func grammarVerbs(r Renderer, eff Effect, full bool) []string {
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
			if f, ok := r.flag(fl); ok && (full || !f.Hide) {
				p += " [" + f.display() + "]"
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
	supported := grammarLine(r.Binary, true)
	if supported == "" {
		supported = strings.ReplaceAll(Grammar(), "\n", " | ")
	}
	return "exec refused: " + r.Msg + ". Supported: " + supported + " Pass outsideSubset:true to ask the owner for this exact command."
}
