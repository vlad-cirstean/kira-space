package execcmd

import (
	"regexp"
	"slices"
	"strings"
	"unicode/utf8"

	"github.com/kirathecat/kira-studio/internal/credshape"
)

// view.go: the approval card's command view. Tokens come from the same tables and scan code the renderer
// used, so the card never disagrees with what ran.

// ViewBodyMax caps a request body in the view and its raw line.
const ViewBodyMax = 64 << 10

const maskText = "••••"

// TokenKind says how the card paints one token.
type TokenKind string

const (
	KindBin    TokenKind = "bin"
	KindVerb   TokenKind = "verb"
	KindArg    TokenKind = "arg"
	KindPath   TokenKind = "path"
	KindFlag   TokenKind = "flag"
	KindValue  TokenKind = "value"
	KindVar    TokenKind = "var"
	KindMasked TokenKind = "masked"
	KindSep    TokenKind = "sep"
	KindCmd    TokenKind = "cmd"
	KindBody   TokenKind = "body"
)

// Part is the line a token belongs to when the card formats the command: head, one line per flag group, tail.
type Part string

const (
	PartHead Part = "head"
	PartFlag Part = "flag"
	PartTail Part = "tail"
)

// Token is one display token in argv order. Parts of one argv element (`--x=v`, a mount, a header) set Join on
// every part after the first. A flag token and its value tokens share Group (1-based occurrence) and Role; the
// flag token carries Note.
type Token struct {
	Text  string    `json:"text"`
	Kind  TokenKind `json:"kind"`
	Part  Part      `json:"part"`
	Group int       `json:"group,omitempty"`
	Role  Role      `json:"role,omitempty"`
	Flag  string    `json:"flag,omitempty"` // canonical long name, on the flag token
	Note  string    `json:"note,omitempty"`
	Join  bool      `json:"join,omitempty"`
}

// View is a command as the card shows it. Raw is one line, shell-quoted, masked like Tokens.
type View struct {
	Tokens []Token `json:"tokens"`
	Raw    string  `json:"raw"`
}

// Note is one consequence note found on a command.
type Note struct {
	Flag string `json:"flag"`
	Text string `json:"text"`
}

var shellSafe = regexp.MustCompile(`^[A-Za-z0-9_@%+=:,./-]+$`)

// ShellQuote quotes s for a POSIX shell: left as is when plain, else in single quotes.
func ShellQuote(s string) string {
	if shellSafe.MatchString(s) {
		return s
	}
	return "'" + strings.ReplaceAll(s, "'", `'\''`) + "'"
}

// ViewOf builds the command view of an argv a renderer accepted. ok is false when the walk refuses it.
func ViewOf(argv []string) (View, bool) {
	if len(argv) == 0 {
		return View{}, false
	}
	ent, ok := Lookup(argv[0])
	if !ok {
		return View{}, false
	}
	if argv[0] == "git" {
		return viewGit(ent, argv)
	}
	return viewTable(ent, argv)
}

// --- building blocks ---

type elemCtx struct {
	part  Part
	group int
	role  Role
}

type builder struct{ toks []Token }

// elem adds the tokens of one argv element. masked is the element text; parts are its tokens (Join inside the
// element already set). An element that needs shell quotes is wrapped in quote tokens, or, as one plain token,
// carries them in its text.
func (b *builder) elem(masked string, parts []Token, c elemCtx, join bool) {
	for i := range parts {
		parts[i].Part, parts[i].Group, parts[i].Role = c.part, c.group, c.role
		if parts[i].Group == 0 {
			parts[i].Role = ""
		}
	}
	parts[0].Join = join
	if q := ShellQuote(masked); q != masked {
		if len(parts) == 1 && parts[0].Kind != KindVar && parts[0].Kind != KindMasked {
			parts[0].Text = q
		} else {
			open := Token{Text: "'", Kind: KindSep, Part: c.part, Group: c.group, Role: parts[0].Role, Join: join}
			closing := open
			closing.Join = true
			parts[0].Join = true
			for i := range parts {
				parts[i].Text = strings.ReplaceAll(parts[i].Text, "'", `'\''`)
			}
			b.toks = append(b.toks, open)
			b.toks = append(b.toks, parts...)
			b.toks = append(b.toks, closing)
			return
		}
	}
	b.toks = append(b.toks, parts...)
}

var reVar = regexp.MustCompile(`\{\{[^{}]*\}\}`)

// textParts splits text on {{variables}}; a mask stays a masked token.
func textParts(text string, kind TokenKind) []Token {
	if text == maskText {
		return []Token{{Text: text, Kind: KindMasked}}
	}
	locs := reVar.FindAllStringIndex(text, -1)
	if len(locs) == 0 {
		return []Token{{Text: text, Kind: kind}}
	}
	var out []Token
	prev := 0
	for _, l := range locs {
		if l[0] > prev {
			out = append(out, Token{Text: text[prev:l[0]], Kind: kind, Join: len(out) > 0})
		}
		out = append(out, Token{Text: text[l[0]:l[1]], Kind: KindVar, Join: len(out) > 0})
		prev = l[1]
	}
	if prev < len(text) {
		out = append(out, Token{Text: text[prev:], Kind: kind, Join: true})
	}
	return out
}

func sepTok(s string) Token { return Token{Text: s, Kind: KindSep, Join: true} }

// concat appends each slice, joining its first token to the previous slice.
func concat(parts ...[]Token) []Token {
	var out []Token
	for _, p := range parts {
		for i, t := range p {
			if i == 0 && len(out) > 0 {
				t.Join = true
			}
			out = append(out, t)
		}
	}
	return out
}

// shapeParts splits one flag value into tokens by the flag's shape.
func shapeParts(shape Shape, v string) []Token {
	switch shape {
	case ShapePath:
		return textParts(v, KindPath)
	case ShapeBody:
		return []Token{{Text: v, Kind: KindBody}}
	case ShapeKV:
		if k, val, ok := strings.Cut(v, "="); ok {
			return concat(textParts(k, KindValue), []Token{sepTok("=")}, textParts(val, KindValue))
		}
	case ShapeMount:
		if p := strings.Split(v, ":"); len(p) == 2 || len(p) == 3 {
			out := concat(textParts(p[0], KindPath), []Token{sepTok(":")}, textParts(p[1], KindPath))
			if len(p) == 3 {
				out = concat(out, []Token{sepTok(":")}, textParts(p[2], KindValue))
			}
			return out
		}
	case ShapeHeader:
		if name, rest, ok := strings.Cut(v, ":"); ok {
			out := concat([]Token{{Text: name, Kind: KindArg}}, []Token{sepTok(":")})
			trimmed := strings.TrimLeft(rest, " ")
			for k, w := range strings.Fields(trimmed) {
				ps := textParts(w, KindValue)
				ps[0].Join = k == 0 && len(trimmed) == len(rest)
				out = append(out, ps...)
			}
			return out
		}
	}
	return textParts(v, KindValue)
}

// --- masking ---

var schemeWords = []string{"bearer", "basic", "token", "digest", "negotiate"}

func maskWord(w string, nameCred bool) bool {
	if strings.Contains(w, "{{") || w == "" {
		return false
	}
	if nameCred && !slices.Contains(schemeWords, strings.ToLower(w)) {
		return true
	}
	return credshape.Value(w)
}

// maskHeader replaces the literal credential words of one `Name: value` header.
func maskHeader(h string) string {
	name, rest, ok := strings.Cut(h, ":")
	if !ok {
		return h
	}
	nameCred := credshape.Name(name)
	words := strings.Fields(rest)
	for i, w := range words {
		if maskWord(w, nameCred) {
			words[i] = maskText
		}
	}
	return name + ": " + strings.Join(words, " ")
}

// maskField replaces the value of a credential-shaped `name=value` form field.
func maskField(f string) string {
	name, val, ok := strings.Cut(f, "=")
	if !ok || val == "" || strings.Contains(val, "{{") {
		return f
	}
	if credshape.Name(name) || credshape.Value(val) {
		return name + "=" + maskText
	}
	return f
}

func capBody(s string) string {
	if len(s) <= ViewBodyMax {
		return s
	}
	cut := ViewBodyMax
	for cut > 0 && !utf8.RuneStart(s[cut]) {
		cut--
	}
	return s[:cut] + "…"
}

// --- table walk ---

type flagEv struct {
	at, valAt int
	f         Flag
	val       string
}

// scan runs the renderer's own scan code over argv and returns every flag it saw, the verb words and where
// a `--` remote command starts (-1 for none). ok is false when argv is refused.
type scanResult struct {
	evs    []flagEv
	verb   Verb
	key    string // verb key: "run", "pr merge"
	nWords int
	ddAt   int
}

func scanTable(r Renderer, argv []string) (scanResult, bool) {
	res := scanResult{ddAt: -1}
	args := argv[1:]
	total := len(args)
	hook := func(a []string, at, valAt int, f Flag, val string) {
		base := 1 + total - len(a)
		ev := flagEv{at: base + at, valAt: -1, f: f, val: val}
		if valAt >= 0 {
			ev.valAt = base + valAt
		}
		res.evs = append(res.evs, ev)
	}
	switch {
	case r.Split:
		r.onFlag = hook
		sp, err := r.split(args, func(string, string) error { return nil })
		if err != nil {
			return res, false
		}
		vr := r.forVerb(sp.Verb)
		if sp.Verb.Inner {
			_, _, err = vr.parseUntil(sp.Rest, 1)
		} else {
			_, err = vr.parseFlags(sp.Rest)
		}
		if err != nil {
			return res, false
		}
		res.verb, res.key, res.nWords = sp.Verb, strings.TrimSpace(sp.Word+" "+sp.Sub), 1
		if sp.Sub != "" {
			res.nWords = 2
		}
	case r.Binary == "kubectl":
		local, remote := splitRemote(args)
		total = len(local)
		r.onFlag = hook
		p, err := r.parseFlags(local)
		if err != nil {
			return res, false
		}
		v, _, err := r.match(p.Pos)
		if err != nil {
			return res, false
		}
		res.verb, res.key, res.nWords = v, strings.Join(p.Pos[:1], ""), 1
		if len(v.Subs) > 0 {
			res.key, res.nWords = p.Pos[0]+" "+p.Pos[1], 2
		}
		if remote != nil {
			res.ddAt = 1 + len(local)
		}
	default:
		r.onFlag = hook
		if _, err := r.parseFlags(args); err != nil {
			return res, false
		}
	}
	return res, true
}

// noteFor returns the first note matching flag f with value val under verb key.
func noteFor(notes []FlagNote, long, val, key string) string {
	for _, n := range notes {
		if n.Long != long || (len(n.Verbs) > 0 && !slices.Contains(n.Verbs, key)) {
			continue
		}
		if n.Value != nil && (val == "" || !n.Value.MatchString(val)) {
			continue
		}
		return n.Text
	}
	return ""
}

func roleOf(r Role) Role {
	if r == "" {
		return RoleBehaviour
	}
	return r
}

func viewTable(ent Entry, argv []string) (View, bool) {
	r := ent.Renderer
	sc, ok := scanTable(r, argv)
	if !ok {
		return View{}, false
	}
	masked, flagAt, isVal := maskScan(r, &sc, argv)
	b := &builder{}
	group, posN := 0, 0
	innerSeen, afterDD := false, false
	for i, e := range masked {
		switch {
		case i == 0:
			b.elem(e, []Token{{Text: e, Kind: KindBin}}, elemCtx{part: PartHead}, false)
		case isVal[i]:
			// emitted with its flag
		case len(flagAt[i]) > 0:
			emitTableFlags(b, r, sc, flagAt[i], e, masked, &group)
		case i == sc.ddAt:
			b.elem(e, []Token{{Text: e, Kind: KindSep}}, elemCtx{part: PartTail}, false)
		case sc.ddAt >= 0 && i > sc.ddAt:
			b.elem(e, textParts(e, KindCmd), elemCtx{part: PartTail}, false)
		case e == "--" && !afterDD && !(sc.verb.Inner && innerSeen):
			afterDD = true
			b.elem(e, []Token{{Text: e, Kind: KindSep}}, elemCtx{part: PartTail}, false)
		case sc.verb.Inner && innerSeen:
			b.elem(e, textParts(e, KindCmd), elemCtx{part: PartTail}, false)
		case posN < sc.nWords:
			posN++
			b.elem(e, []Token{{Text: e, Kind: KindVerb}}, elemCtx{part: PartHead}, false)
		case sc.verb.Inner:
			innerSeen = true
			b.elem(e, textParts(e, KindArg), elemCtx{part: PartTail}, false)
		default:
			b.elem(e, textParts(e, positionalKind(sc.verb)), elemCtx{part: positionalPart(afterDD)}, false)
		}
	}
	return finishView(b, masked)
}

func positionalKind(v Verb) TokenKind {
	if v.PathArgs {
		return KindPath
	}
	return KindArg
}

func positionalPart(afterDD bool) Part {
	if afterDD {
		return PartTail
	}
	return PartHead
}

// maskScan masks credential-shaped and oversized flag values in a copy of argv, and indexes the scan's flag
// events by the element holding the flag and the elements that are separate values.
func maskScan(r Renderer, sc *scanResult, argv []string) (masked []string, flagAt map[int][]flagEv, isVal map[int]bool) {
	masked = slices.Clone(argv)
	flagAt = map[int][]flagEv{}
	isVal = map[int]bool{}
	for i, ev := range sc.evs {
		if ev.valAt >= 0 {
			if val := maskedValue(r, ev); val != ev.val {
				if ev.valAt == ev.at {
					masked[ev.at] = masked[ev.at][:len(masked[ev.at])-len(ev.val)] + val
				} else {
					masked[ev.valAt] = val
				}
				sc.evs[i].val = val
			}
			if ev.valAt != ev.at {
				isVal[ev.valAt] = true
			}
		}
		flagAt[ev.at] = append(flagAt[ev.at], sc.evs[i])
	}
	return masked, flagAt, isVal
}

func maskedValue(r Renderer, ev flagEv) string {
	switch {
	case ev.f.Shape == ShapeHeader:
		return maskHeader(ev.val)
	case ev.f.Shape == ShapeKV && r.Binary == "curl":
		return maskField(ev.val)
	case ev.f.Shape == ShapeBody:
		return capBody(ev.val)
	}
	return ev.val
}

// emitTableFlags emits the flag occurrences held in one argv element, and for a separate value its element.
func emitTableFlags(b *builder, r Renderer, sc scanResult, evs []flagEv, e string, masked []string, group *int) {
	valueOf := func(ev flagEv, c elemCtx) {
		if ev.valAt > ev.at {
			b.elem(masked[ev.valAt], shapeParts(ev.f.Shape, ev.val), c, false)
		}
	}
	if strings.HasPrefix(e, "--") {
		ev := evs[0]
		*group++
		c := elemCtx{part: PartFlag, group: *group, role: roleOf(ev.f.Role)}
		text := e
		parts := []Token{}
		if ev.valAt == ev.at {
			text = e[:len(e)-len(ev.val)-1]
		}
		flag := Token{Text: text, Kind: KindFlag, Flag: ev.f.Long, Note: noteFor(r.Notes, ev.f.Long, ev.val, sc.key)}
		parts = append(parts, flag)
		if ev.valAt == ev.at {
			parts = concat(parts, []Token{sepTok("=")}, shapeParts(ev.f.Shape, ev.val))
		}
		b.elem(e, parts, c, false)
		valueOf(ev, c)
		return
	}
	pos := 1
	for _, ev := range evs {
		*group++
		c := elemCtx{part: PartFlag, group: *group, role: roleOf(ev.f.Role)}
		text := "-" + string(e[pos])
		pos++
		flag := Token{Text: text, Kind: KindFlag, Flag: ev.f.Long, Note: noteFor(r.Notes, ev.f.Long, ev.val, sc.key)}
		parts := []Token{flag}
		piece := text
		if ev.valAt == ev.at {
			parts = concat(parts, shapeParts(ev.f.Shape, ev.val))
			piece += ev.val
			pos = len(e)
		}
		b.elem(piece, parts, c, false)
		valueOf(ev, c)
	}
}

func finishView(b *builder, masked []string) (View, bool) {
	q := make([]string, len(masked))
	for i, m := range masked {
		q[i] = ShellQuote(m)
	}
	return View{Tokens: b.toks, Raw: strings.Join(q, " ")}, true
}

// --- git ---

func viewGit(ent Entry, argv []string) (View, bool) {
	g, err := ParseGit(argv)
	if err != nil {
		return View{}, false
	}
	r := ent.Renderer
	key := g.Verb
	if g.Sub != "" {
		key += " " + g.Sub
	}
	verb, _ := r.lookup(g.Verb, g.Sub)
	b := &builder{}
	group := 0
	b.elem("git", []Token{{Text: "git", Kind: KindBin}}, elemCtx{part: PartHead}, false)
	for i := 1; i < g.preVerb && i < len(argv); i++ {
		e := argv[i]
		switch {
		case e == "-C" && i+1 < g.preVerb:
			b.elem(e, []Token{{Text: e, Kind: KindFlag, Flag: "dir"}}, elemCtx{part: PartHead}, false)
			i++
			b.elem(argv[i], textParts(argv[i], KindPath), elemCtx{part: PartHead}, false)
		default:
			b.elem(e, []Token{{Text: e, Kind: KindFlag}}, elemCtx{part: PartHead}, false)
		}
	}
	i := g.preVerb
	if i >= len(argv) {
		return View{}, false
	}
	b.elem(argv[i], []Token{{Text: argv[i], Kind: KindVerb}}, elemCtx{part: PartHead}, false)
	i++
	if g.Sub != "" && i < len(argv) && argv[i] == g.Sub {
		b.elem(argv[i], []Token{{Text: argv[i], Kind: KindVerb}}, elemCtx{part: PartHead}, false)
		i++
	}
	afterDD := false
	for ; i < len(argv); i++ {
		e := argv[i]
		switch {
		case afterDD:
			b.elem(e, textParts(e, KindPath), elemCtx{part: PartTail}, false)
		case e == "--":
			afterDD = true
			b.elem(e, []Token{{Text: e, Kind: KindSep}}, elemCtx{part: PartTail}, false)
		case len(e) > 1 && e[0] == '-':
			i = emitGitFlag(b, r, &g, key, argv, i, &group)
		default:
			kind := KindArg
			if verb.PathArgs && (g.Sub != "add" || e == g.Path) {
				kind = KindPath
			}
			b.elem(e, textParts(e, kind), elemCtx{part: PartHead}, false)
		}
	}
	return finishView(b, argv)
}

// emitGitFlag emits the flag element at argv[i] (and its separate value) and returns the last index used.
func emitGitFlag(b *builder, r Renderer, g *GitCmd, key string, argv []string, i int, group *int) int {
	e := argv[i]
	rec, known := g.flags[e]
	if !known && reGitCleanCluster.MatchString(e) && len(e) > 2 {
		for _, c := range e[1:] {
			*group++
			canon := string(c)
			emitGitOne(b, r, key, "-"+canon, canon, "", elemCtx{part: PartFlag, group: *group, role: gitRole(canon)}, nil)
		}
		return i
	}
	canon := strings.TrimLeft(e, "-")
	if known {
		canon = rec.Canon
	}
	*group++
	c := elemCtx{part: PartFlag, group: *group, role: gitRole(canon)}
	switch {
	case known && rec.Attached && strings.HasPrefix(e, "--"):
		name, val, _ := strings.Cut(e, "=")
		emitGitOne(b, r, key, name, canon, val, c, textParts(val, KindValue))
	case known && rec.Attached:
		emitGitOne(b, r, key, e[:2], canon, e[2:], c, textParts(e[2:], KindValue))
	case known && rec.Next && i+1 < len(argv):
		emitGitOne(b, r, key, e, canon, argv[i+1], c, nil)
		b.elem(argv[i+1], textParts(argv[i+1], KindValue), c, false)
		return i + 1
	case !known:
		c.role = RoleOutput
		if name, val, ok := strings.Cut(e, "="); ok && strings.HasPrefix(e, "--") {
			emitGitOne(b, r, key, name, strings.TrimLeft(name, "-"), val, c, textParts(val, KindValue))
		} else {
			emitGitOne(b, r, key, e, canon, "", c, nil)
		}
	default:
		emitGitOne(b, r, key, e, canon, "", c, nil)
	}
	return i
}

func gitRole(canon string) Role { return roleOf(gitRoles[canon]) }

// emitGitOne emits one flag element: the flag token, and when val parts are given an attached `=` or direct value.
func emitGitOne(b *builder, r Renderer, key, text, canon, val string, c elemCtx, valParts []Token) {
	flag := Token{Text: text, Kind: KindFlag, Flag: canon, Note: noteFor(r.Notes, canon, val, key)}
	parts := []Token{flag}
	whole := text
	if valParts != nil {
		if strings.HasPrefix(text, "--") {
			parts = concat(parts, []Token{sepTok("=")}, valParts)
			whole = text + "=" + val
		} else {
			parts = concat(parts, valParts)
			whole = text + val
		}
	}
	b.elem(whole, parts, c, false)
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
		if seen[n.Long] || !verbPresent(n.Verbs, argv) || !noteHits(r, n, argv) {
			continue
		}
		seen[n.Long] = true
		out = append(out, Note{Flag: "--" + n.Long, Text: n.Text})
	}
	return out
}

// noteHits reports whether argv spells the note's flag (and, when the note has a value match, a matching value).
func noteHits(r Renderer, n FlagNote, argv []string) bool {
	short := n.Short
	if short == "" {
		if f, ok := r.flag(n.Long); ok {
			short = f.Short
		}
	}
	for i := 1; i < len(argv); i++ {
		e := argv[i]
		if e == "--" {
			return false
		}
		var val string
		switch {
		case e == "--"+n.Long, short != "" && e == "-"+short:
			if n.Value != nil && i+1 < len(argv) {
				val = argv[i+1]
			}
		case strings.HasPrefix(e, "--"+n.Long+"="):
			val = e[len(n.Long)+3:]
		default:
			continue
		}
		if n.Value == nil || n.Value.MatchString(val) {
			return true
		}
	}
	return false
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
