package execcmd

import (
	"slices"
	"strings"
)

// outside.go: the card's view of a command no table covers. Its argv is literal (Parse refuses every
// expansion), so the view walks the words the command spawns with, no table scan.

// OutsideView is the formatted, highlighted view of an outside-subset command: the same token kinds and line
// breaks as a table command, from the argv alone. A registered binary adds verb words and boolean flags from
// its table; fields stay empty. Raw is the shell-quoted argv, not the agent's text.
func OutsideView(c Cmd) View {
	argv := c.Argv
	b := &builder{}
	b.elem(argv[0], []Token{{Text: argv[0], Kind: KindBin}}, elemBin)
	ent, registered := Lookup(argv[0])
	r := ent.Renderer
	verbSeen, afterDD, wantsValue := false, false, false
	for i := 1; i < len(argv); i++ {
		e := argv[i]
		switch {
		case afterDD:
			b.elem(e, textParts(e, KindCmd), elemOther)
		case e == "--":
			afterDD, wantsValue = true, false
			b.elem(e, []Token{{Text: e, Kind: KindSep}}, elemOther)
		case len(e) > 1 && e[0] == '-':
			name, val, attached := strings.Cut(e, "=")
			if !attached || !strings.HasPrefix(e, "--") {
				name, val, attached = e, "", false
			}
			parts := []Token{{Text: name, Kind: KindFlag}}
			if attached {
				parts = concat(parts, []Token{sepTok("=")}, numberize(textParts(val, KindValue)))
			}
			b.elem(e, parts, elemFlag)
			wantsValue = !attached && !outsideBool(r, registered, name)
		case wantsValue:
			wantsValue = false
			b.elem(e, numberize(textParts(e, KindValue)), elemValue)
		case registered && !verbSeen && outsideVerb(r, e):
			verbSeen = true
			b.elem(e, []Token{{Text: e, Kind: KindVerb}}, elemVerb)
			if i+1 < len(argv) && outsideSub(r, e, argv[i+1]) {
				i++
				b.elem(argv[i], []Token{{Text: argv[i], Kind: KindVerb}}, elemVerb)
			}
		default:
			b.elem(e, numberize(textParts(e, KindArg)), elemOther)
		}
	}
	v, _ := finishView(b, newFieldBuilder(nil), argv)
	v = withRedirects(v, c.Redirects)
	v.Fields = []Field{} // the redirect field is for table commands; this card shows the tokens
	return v
}

// outsideBool reports whether the binary's table knows the flag as a boolean: every flag of that spelling.
func outsideBool(r Renderer, registered bool, name string) bool {
	if !registered {
		return false
	}
	spells := func(f Flag) bool { return name == "--"+f.Long || (f.Short != "" && name == "-"+f.Short) }
	return slices.ContainsFunc(r.Flags, spells) && !slices.ContainsFunc(r.Flags, func(f Flag) bool { return spells(f) && !f.isBool() })
}

// outsideVerb reports whether word starts a verb of the table.
func outsideVerb(r Renderer, word string) bool {
	return slices.ContainsFunc(r.Verbs, func(v Verb) bool { return slices.Contains(v.Names, word) })
}

// outsideSub reports whether next is a sub word of a verb named verb.
func outsideSub(r Renderer, verb, next string) bool {
	return slices.ContainsFunc(r.Verbs, func(v Verb) bool { return slices.Contains(v.Names, verb) && slices.Contains(v.Subs, next) })
}

// outsideTargetFlags are the flags that name the rule target of a registered CLI, long and short spellings.
var outsideTargetFlags = map[string][]string{
	"kubectl": {"--context"},
	"docker":  {"--context", "-c"},
	"gh":      {"--repo", "-R"},
}

// outsideOverrideFlags change which cluster or daemon a command reaches without being its rule target: a
// command that carries one has an unreadable target.
var outsideOverrideFlags = map[string][]string{
	"kubectl": {"--cluster", "--user", "--server", "-s", "--kubeconfig"},
	"docker":  {"--host", "-H"},
}

// outsideShortOverride reports a short override flag with its value attached: kubectl -sURL, docker -Hhost.
func outsideShortOverride(bin, e string) bool {
	return len(e) > 2 && e[0] == '-' && e[1] != '-' && (bin == "kubectl" && e[1] == 's' || bin == "docker" && e[1] == 'H')
}

// outsideKnownFlag reports whether the binary's table spells the flag, so its arity is certain.
func outsideKnownFlag(r Renderer, registered bool, name string) bool {
	return registered && slices.ContainsFunc(r.Flags, func(f Flag) bool { return name == "--"+f.Long || (f.Short != "" && name == "-"+f.Short) })
}

// OutsideProbe reads what an exec rule needs from a raw command lexically: the first table verb word and the
// rule target. known is false unless one target flag appears, with one value, and no flag redirects the
// command elsewhere, so a caller fails closed. verb is empty (every verb) when it cannot be told with
// certainty: a flag of unknown arity before it may have swallowed the real verb. A gh target is HOST/OWNER/REPO,
// the form its rules name.
func OutsideProbe(argv []string) (verb, target string, known bool) {
	if len(argv) == 0 {
		return "", "", false
	}
	ent, registered := Lookup(argv[0])
	p := &probe{bin: argv[0], r: ent.Renderer, registered: registered, flags: outsideTargetFlags[argv[0]]}
	for _, e := range argv[1:] {
		switch {
		case p.afterDD:
		case e == "--":
			p.afterDD, p.wantsValue, p.targetValue = true, false, false
		case len(e) > 1 && e[0] == '-':
			p.flag(e)
		case p.wantsValue:
			if p.targetValue {
				p.targets = append(p.targets, p.norm(e))
			}
			p.wantsValue, p.targetValue = false, false
		case p.registered && p.verb == "" && !p.uncertain && outsideVerb(p.r, e):
			p.verb = e
		}
	}
	if len(p.targets) == 0 || p.overridden {
		return p.verb, "", false
	}
	for _, t := range p.targets[1:] {
		if t != p.targets[0] {
			return p.verb, "", false
		}
	}
	return p.verb, p.targets[0], true
}

// probe is OutsideProbe's scan state.
type probe struct {
	bin        string
	r          Renderer
	registered bool
	flags      []string
	verb       string
	targets    []string
	// afterDD: past `--`. wantsValue: the last flag takes the next word; targetValue: that word is a target.
	afterDD, wantsValue, targetValue bool
	// overridden: a flag moves the command to another cluster or daemon. uncertain: a flag of unknown arity
	// came before the verb.
	overridden, uncertain bool
}

// norm is a target in the form the rules name: gh targets are HOST/OWNER/REPO.
func (p *probe) norm(t string) string {
	if p.bin == "gh" {
		return ghTarget(t, "")
	}
	return t
}

// flag reads one dash word.
func (p *probe) flag(e string) {
	name, val, attached := strings.Cut(e, "=")
	if !attached || !strings.HasPrefix(e, "--") {
		name, val, attached = e, "", false
	}
	p.wantsValue, p.targetValue = false, false
	switch {
	// After the verb docker's -c is another flag (run's --cpu-shares), not the context.
	case slices.Contains(p.flags, name) && !(p.bin == "docker" && name == "-c" && p.verb != ""):
		if attached {
			p.targets = append(p.targets, p.norm(val))
		}
		p.wantsValue, p.targetValue = !attached, !attached
	case p.bin == "gh" && strings.HasPrefix(e, "-R") && len(e) > 2 && !strings.HasPrefix(e, "--"):
		p.targets = append(p.targets, p.norm(e[2:]))
	case slices.Contains(outsideOverrideFlags[p.bin], name) || outsideShortOverride(p.bin, e):
		p.overridden = true
		p.wantsValue = !attached && slices.Contains(outsideOverrideFlags[p.bin], e)
	default:
		if !attached && !outsideKnownFlag(p.r, p.registered, name) && p.verb == "" {
			p.uncertain = true
		}
		p.wantsValue = !attached && !outsideBool(p.r, p.registered, name)
	}
}

// --- outside notes ---

// OutsideNotes finds consequence notes on an unclassified command by lexical match: `--long`, `--long=v`,
// `--long v` and the flag's short letter, for a registered binary. Dedupes by flag.
func OutsideNotes(argv []string) []Note {
	if len(argv) == 0 {
		return nil
	}
	ent, ok := Lookup(argv[0])
	if !ok {
		return nil
	}
	r := ent.Renderer
	var out []Note
	seen := map[string]bool{}
	for _, n := range slices.Concat(r.Notes, r.OutsideNotes) {
		if seen[n.Long] || n.Text == "" || !verbPresent(n.Verbs, argv) {
			continue
		}
		arg, hit := noteHits(r, n, argv)
		if !hit {
			continue
		}
		seen[n.Long] = true
		out = append(out, Note{Flag: "--" + n.Long, Text: n.Text, Tone: n.Tone, Arg: arg})
	}
	return out
}

// noteHits reports whether argv spells the note's flag (and, when the note has a value match, a matching value).
// arg is the spelling that matched, without an attached `=value`.
func noteHits(r Renderer, n FlagNote, argv []string) (arg string, ok bool) {
	short := n.Short
	if short == "" {
		if f, ok := r.flag(n.Long); ok {
			short = f.Short
		}
	}
	for i := 1; i < len(argv); i++ {
		e := argv[i]
		if e == "--" {
			return "", false
		}
		var val string
		switch {
		case e == "--"+n.Long, short != "" && e == "-"+short:
			if n.Value != nil && i+1 < len(argv) {
				val = argv[i+1]
			}
		case strings.HasPrefix(e, "--"+n.Long+"="):
			val = e[len(n.Long)+3:]
			e = "--" + n.Long
		default:
			continue
		}
		if n.Value == nil || n.Value.MatchString(val) {
			return e, true
		}
	}
	return "", false
}

// verbPresent reports whether every word of one of the verb keys occurs in argv (no keys: always).
func verbPresent(keys []string, argv []string) bool {
	if len(keys) == 0 {
		return true
	}
	for _, k := range keys {
		if !slices.ContainsFunc(strings.Fields(k), func(w string) bool { return !slices.Contains(argv[1:], w) }) {
			return true
		}
	}
	return false
}
