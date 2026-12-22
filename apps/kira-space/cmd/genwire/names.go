package main

import (
	"strings"
	"unicode"
	"unicode/utf8"
)

// words splits an identifier or a dotted, colon separated or camelCase value into its words.
// "URLArgs" is URL, Args; "connectionIDs" is connection, IDs.
func words(s string) []string {
	var out []string
	var cur []rune
	flush := func() {
		if len(cur) > 0 {
			out = append(out, string(cur))
			cur = nil
		}
	}
	r := []rune(s)
	for i, c := range r {
		if !unicode.IsLetter(c) && !unicode.IsDigit(c) {
			flush()
			continue
		}
		if unicode.IsUpper(c) && len(cur) > 0 {
			prev := cur[len(cur)-1]
			switch {
			case unicode.IsLower(prev) || unicode.IsDigit(prev):
				flush()
			case i+1 < len(r) && unicode.IsLower(r[i+1]) && !closesAcronym(r, i+1):
				flush()
			}
		}
		cur = append(cur, c)
	}
	flush()
	return out
}

// closesAcronym reports a lone "s" ending an acronym, as in IDs.
func closesAcronym(r []rune, i int) bool {
	return r[i] == 's' && (i+1 == len(r) || !unicode.IsLower(r[i+1]))
}

func upperCamel(s string) string {
	var b strings.Builder
	for _, w := range words(s) {
		r := []rune(strings.ToLower(w))
		r[0] = unicode.ToUpper(r[0])
		b.WriteString(string(r))
	}
	return b.String()
}

func snake(s string) string {
	w := words(s)
	for i := range w {
		w[i] = strings.ToLower(w[i])
	}
	return strings.Join(w, "_")
}

func startsWithDigit(s string) bool {
	r, _ := utf8.DecodeRuneInString(s)
	return unicode.IsDigit(r)
}

func screaming(s string) string {
	name := strings.ToUpper(snake(s))
	if name == "" {
		return "EMPTY"
	}
	if startsWithDigit(name) {
		return "V_" + name
	}
	return name
}

var rustKeywords = map[string]bool{
	"as": true, "break": true, "const": true, "continue": true, "else": true, "enum": true, "extern": true,
	"false": true, "fn": true, "for": true, "if": true, "impl": true, "in": true, "let": true, "loop": true,
	"match": true, "mod": true, "move": true, "mut": true, "pub": true, "ref": true, "return": true,
	"static": true, "struct": true, "trait": true, "true": true, "type": true, "unsafe": true, "use": true,
	"where": true, "while": true, "async": true, "await": true, "dyn": true, "abstract": true, "become": true,
	"box": true, "do": true, "final": true, "gen": true, "macro": true, "override": true, "priv": true,
	"typeof": true, "unsized": true, "virtual": true, "yield": true, "try": true,
}

// rustField turns a JSON name into a field identifier; serde drops the r# of a raw identifier.
func rustField(json string) (ident, wire string) {
	name := snake(json)
	switch {
	case name == "":
		name = "field"
	case startsWithDigit(name):
		name = "f_" + name
	}
	wire = name
	switch {
	case name == "self" || name == "super" || name == "crate" || name == "_":
		name += "_"
		wire = name
	case rustKeywords[name]:
		name = "r#" + name
	}
	return name, wire
}
