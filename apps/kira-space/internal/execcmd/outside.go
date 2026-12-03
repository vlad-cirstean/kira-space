package execcmd

import (
	"slices"
	"strings"
)

// outside.go: the card's view of an uncovered command; literal argv, so no table scan.

// OutsideView formats an outside-subset command from argv alone; Raw is the shell-quoted argv.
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
	v.Fields = []Field{} // redirects are table-only; the card shows tokens
	return v
}

// outsideBool reports whether the binary's table knows the flag as a boolean.
func outsideBool(r Renderer, registered bool, name string) bool {
	if !registered {
		return false
	}
	spells := func(f Flag) bool { return name == "--"+f.Long || (f.Short != "" && name == "-"+f.Short) }
	return slices.ContainsFunc(r.Flags, spells) && !slices.ContainsFunc(r.Flags, func(f Flag) bool { return spells(f) && !f.isBool() })
}

func outsideVerb(r Renderer, word string) bool {
	return slices.ContainsFunc(r.Verbs, func(v Verb) bool { return slices.Contains(v.Names, word) })
}

func outsideSub(r Renderer, verb, next string) bool {
	return slices.ContainsFunc(r.Verbs, func(v Verb) bool { return slices.Contains(v.Names, verb) && slices.Contains(v.Subs, next) })
}

// outsideTargetFlags are a registered CLI's rule-target flags, long and short.
var outsideTargetFlags = map[string][]string{
	"kubectl": {"--context"},
	"docker":  {"--context", "-c"},
	"gh":      {"--repo", "-R"},
}

// outsideOverrideFlags redirect a command to another cluster or daemon, making its target
// unreadable.
var outsideOverrideFlags = map[string][]string{
	"kubectl": {"--cluster", "--user", "--server", "-s", "--kubeconfig"},
	"docker":  {"--host", "-H"},
}

// outsideShortOverride reports an attached-value short override: kubectl -sURL, docker -Hhost.
func outsideShortOverride(bin, e string) bool {
	return len(e) > 2 && e[0] == '-' && e[1] != '-' && (bin == "kubectl" && e[1] == 's' || bin == "docker" && e[1] == 'H')
}

// outsideKnownFlag reports whether the binary's table spells the flag, so its arity is certain.
func outsideKnownFlag(r Renderer, registered bool, name string) bool {
	return registered && slices.ContainsFunc(r.Flags, func(f Flag) bool { return name == "--"+f.Long || (f.Short != "" && name == "-"+f.Short) })
}

// OutsideProbe reads the verb and target lexically; known is false when unsure, so callers fail
// closed.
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

type probe struct {
	bin        string
	r          Renderer
	registered bool
	flags      []string
	verb       string
	targets    []string
	// afterDD is past `--`; wantsValue and targetValue track a flag's next word.
	afterDD, wantsValue, targetValue bool
	// overridden: a flag redirects the command; uncertain: a flag of unknown arity preceded the
	// verb.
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

// OutsideNotes finds consequence notes on an unclassified command by lexical flag match, deduped by
// flag.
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

// noteHits reports whether argv spells the note's flag, with a matching value if required.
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

// verbPresent reports whether argv has every word of some verb key (no keys: always).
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
