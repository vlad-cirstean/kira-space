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
	b.WriteString(grammarHead(r))
	if len(r.Verbs) == 0 {
		for _, f := range r.Flags {
			b.WriteString(" " + optional(f))
		}
	}
	gitSeen := map[string]bool{}
	for _, eff := range []Effect{Read, Write, Destructive} {
		if parts := grammarVerbs(r, eff, gitSeen); len(parts) > 0 {
			b.WriteString(" " + string(eff) + ": " + strings.Join(parts, "; ") + ".")
		}
	}
	if r.Note != "" {
		b.WriteString(" " + r.Note + ".")
	}
	return b.String()
}

// grammarHead is the binary name and its global flags.
func grammarHead(r Renderer) string {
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
	return b.String()
}

// verbForm is one verb's grammar with its binary's global flags: what a refusal quotes.
func verbForm(r Renderer, v Verb) string {
	return grammarHead(r) + " " + grammarVerb(r, v, map[string]bool{})
}

// verbNames lists a binary's verbs, for a refusal before any verb matched. A table with no verbs (curl)
// quotes its whole line.
func verbNames(r Renderer) string {
	if len(r.Verbs) == 0 {
		return GrammarLine(r.Binary)
	}
	var order []string
	subs := map[string][]string{}
	for _, v := range r.Verbs {
		name := strings.Join(v.Names, "|")
		if _, seen := subs[name]; !seen {
			order = append(order, name)
			subs[name] = nil
		}
		for _, s := range v.Subs {
			if !slices.Contains(subs[name], s) {
				subs[name] = append(subs[name], s)
			}
		}
	}
	for i, name := range order {
		if len(subs[name]) > 0 {
			order[i] = name + " " + strings.Join(subs[name], "|")
		}
	}
	return r.Binary + " verbs: " + strings.Join(order, ", ")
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
func grammarVerbs(r Renderer, eff Effect, gitSeen map[string]bool) []string {
	var parts []string
	for _, v := range r.Verbs {
		if v.Effect == eff {
			parts = append(parts, grammarVerb(r, v, gitSeen))
		}
	}
	return parts
}

// grammarVerb renders one verb.
func grammarVerb(r Renderer, v Verb, gitSeen map[string]bool) string {
	p := strings.Join(v.Names, "|")
	if len(v.Subs) > 0 {
		p += " " + strings.Join(v.Subs, "|")
	}
	if v.Args != "" {
		p += " " + v.Args
	}
	needText, needed := grammarNeed(r, v)
	p += needText
	if r.Binary == "git" {
		p += gitFlagText(v, p, gitSeen)
	}
	for _, fl := range v.Flags {
		if f, ok := r.flag(fl); ok && !needed[fl] && !slices.Contains(r.Global, fl) {
			p += " " + optional(f)
		}
	}
	return p
}

// grammarNeed renders a verb's required flag groups and names the flags they cover.
func grammarNeed(r Renderer, v Verb) (string, map[string]bool) {
	var b strings.Builder
	needed := map[string]bool{}
	for _, group := range v.Need {
		fs := make([]string, len(group))
		for i, long := range group {
			needed[long] = true
			f, _ := r.flag(long)
			fs[i] = f.display()
		}
		if len(fs) == 1 {
			b.WriteString(" " + fs[0])
		} else {
			b.WriteString(" (" + strings.Join(fs, " | ") + ")")
		}
	}
	return b.String(), needed
}

// gitFlagText lists the flags of the git tables a verb entry covers, each table once per grammar line.
func gitFlagText(v Verb, have string, seen map[string]bool) string {
	var b strings.Builder
	for _, k := range gitVerbKeys(v) {
		t, ok := gitVerbFlags[k]
		if !ok || seen[k] {
			continue
		}
		seen[k] = true
		for _, f := range t.grammar() {
			if !strings.Contains(have+b.String(), f) {
				b.WriteString(" " + f)
			}
		}
	}
	return b.String()
}

// Error is the one refusal text agents see. A grammar refusal names the cause, the form of the refused verb
// (or the binary's verbs) and the next step; a reduction refusal states only the reason.
func (r *Refusal) Error() string {
	if !r.Escapable {
		return r.Msg
	}
	s := "exec refused: " + r.Msg + "."
	if r.Form != "" {
		s += " Form: " + strings.TrimSuffix(r.Form, ".") + "."
	}
	return s + " Next: rewrite it in the grammar; set outsideSubset only if no form can do the job."
}
