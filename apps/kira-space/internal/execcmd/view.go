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
	KindNumber TokenKind = "number" // fields only: an all-digit value or arg
)

// Part is the line a token belongs to when the card formats the command: head, one line per flag group, tail,
// then one line per redirect.
type Part string

const (
	PartHead Part = "head"
	PartFlag Part = "flag"
	PartTail Part = "tail"
	PartOut  Part = "out"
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
	Fields []Field `json:"fields"`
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

// redirectNote explains a `>` or `>>` line on the card.
const redirectNote = "Writes stdout to this worktree file."

// ViewOf builds the command view of a rendered command: its argv, then its redirects. ok is false when the
// walk refuses the argv.
func ViewOf(res Result) (View, bool) {
	argv := res.Argv
	if len(argv) == 0 {
		return View{}, false
	}
	ent, ok := Lookup(argv[0])
	if !ok {
		return View{}, false
	}
	var v View
	if argv[0] == "git" {
		v, ok = viewGit(ent, argv)
	} else {
		v, ok = viewTable(ent, argv)
	}
	if !ok {
		return View{}, false
	}
	return withRedirects(v, res.Redirs), true
}

// withRedirects adds one out line per redirect, in a flag group of its own.
func withRedirects(v View, rds []Redirect) View {
	group := 0
	for _, t := range v.Tokens {
		group = max(group, t.Group)
	}
	for _, rd := range rds {
		group++
		v.Tokens = append(v.Tokens,
			Token{Text: rd.Op, Kind: KindFlag, Part: PartOut, Group: group, Role: RoleOutput, Note: redirectNote},
			Token{Text: ShellQuote(rd.As), Kind: KindPath, Part: PartOut, Group: group, Role: RoleOutput})
		v.Raw += " " + rd.Op + " " + ShellQuote(rd.As)
		id, val := redirectField(rd)
		if i := slices.IndexFunc(v.Fields, func(f Field) bool { return f.ID == id }); i >= 0 {
			v.Fields[i].Values = append(v.Fields[i].Values, val)
			continue
		}
		v.Fields = append(v.Fields, Field{ID: id, Label: fieldLabel(id), Values: []FieldValue{val}, bucket: bucketRedirect})
	}
	return v
}

// Title is the command's one-line name: curl `METHOD host`, else the binary, action and head positionals
// (`kubectl get pods`).
func (r Result) Title() string {
	if r.Curl != nil {
		return r.Verb + " " + r.Host
	}
	v, ok := ViewOf(r)
	if !ok {
		return r.Binary
	}
	words := []string{r.Binary}
	for _, f := range v.Fields {
		if !f.head {
			continue
		}
		for _, val := range f.Values {
			words = append(words, partsText(val.Parts))
		}
	}
	return strings.Join(words, " ")
}

// partsText is the text of parts: a space before each part that does not Join.
func partsText(parts []Token) string {
	var b strings.Builder
	for i, p := range parts {
		if i > 0 && !p.Join {
			b.WriteByte(' ')
		}
		b.WriteString(p.Text)
	}
	return b.String()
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
	pos := sc.verb.Pos
	if len(pos) == 0 {
		pos = r.Pos
	}
	fb := newFieldBuilder(pos)
	group, posN := 0, 0
	innerSeen, afterDD := false, false
	for i, e := range masked {
		switch {
		case i == 0:
			b.elem(e, []Token{{Text: e, Kind: KindBin}}, elemCtx{part: PartHead}, false)
		case isVal[i]:
			// emitted with its flag
		case len(flagAt[i]) > 0:
			emitTableFlags(b, fb, r, sc, flagAt[i][0], e, masked, &group)
		case i == sc.ddAt:
			b.elem(e, []Token{{Text: e, Kind: KindSep}}, elemCtx{part: PartTail}, false)
		case sc.ddAt >= 0 && i > sc.ddAt:
			b.elem(e, textParts(e, KindCmd), elemCtx{part: PartTail}, false)
			fb.cmd(e)
		case e == "--" && !afterDD && !(sc.verb.Inner && innerSeen):
			afterDD = true
			b.elem(e, []Token{{Text: e, Kind: KindSep}}, elemCtx{part: PartTail}, false)
		case sc.verb.Inner && innerSeen:
			b.elem(e, textParts(e, KindCmd), elemCtx{part: PartTail}, false)
			fb.cmd(e)
		case posN < sc.nWords:
			posN++
			b.elem(e, []Token{{Text: e, Kind: KindVerb}}, elemCtx{part: PartHead}, false)
			fb.action(e)
		case sc.verb.Inner:
			innerSeen = true
			b.elem(e, textParts(e, KindArg), elemCtx{part: PartTail}, false)
			fb.positional(e, KindArg, false)
		default:
			b.elem(e, textParts(e, positionalKind(sc.verb)), elemCtx{part: positionalPart(afterDD)}, false)
			fb.positional(e, positionalKind(sc.verb), true)
		}
	}
	return finishView(b, fb, masked)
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
	case ev.f.Shape == ShapeKV:
		return maskField(ev.val)
	case ev.f.Shape == ShapeBody:
		return capBody(ev.val)
	}
	return ev.val
}

// emitTableFlags emits the flag held in argv element e, and for a separate value its element.
func emitTableFlags(b *builder, fb *fieldBuilder, r Renderer, sc scanResult, ev flagEv, e string, masked []string, group *int) {
	*group++
	c := elemCtx{part: PartFlag, group: *group, role: roleOf(ev.f.Role)}
	text := e
	if ev.valAt == ev.at {
		text = e[:len(e)-len(ev.val)-1]
	}
	parts := []Token{{Text: text, Kind: KindFlag, Flag: ev.f.Long, Note: noteFor(r.Notes, ev.f.Long, ev.val, sc.key)}}
	if ev.valAt == ev.at {
		parts = concat(parts, []Token{sepTok("=")}, shapeParts(ev.f.Shape, ev.val))
	}
	b.elem(e, parts, c, false)
	if ev.valAt > ev.at {
		b.elem(masked[ev.valAt], shapeParts(ev.f.Shape, ev.val), c, false)
	}
	fb.flag(r, ev.f, ev.val, sc.key)
}

func finishView(b *builder, fb *fieldBuilder, masked []string) (View, bool) {
	q := make([]string, len(masked))
	for i, m := range masked {
		q[i] = ShellQuote(m)
	}
	return View{Tokens: b.toks, Raw: strings.Join(q, " "), Fields: fb.fields()}, true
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
	fb := newFieldBuilder(verb.Pos)
	group := 0
	b.elem("git", []Token{{Text: "git", Kind: KindBin}}, elemCtx{part: PartHead}, false)
	for i := 1; i < g.preVerb && i < len(argv); i++ {
		e := argv[i]
		switch {
		case e == "-C" && i+1 < g.preVerb:
			b.elem(e, []Token{{Text: e, Kind: KindFlag, Flag: "dir"}}, elemCtx{part: PartHead}, false)
			i++
			b.elem(argv[i], textParts(argv[i], KindPath), elemCtx{part: PartHead}, false)
			if f, ok := r.flag("dir"); ok {
				fb.add(fieldID(f), roleBucket(f.Role), false, FieldValue{Parts: textParts(argv[i], KindPath)})
			}
		default:
			b.elem(e, []Token{{Text: e, Kind: KindFlag}}, elemCtx{part: PartHead}, false)
		}
	}
	i := g.preVerb
	if i >= len(argv) {
		return View{}, false
	}
	b.elem(argv[i], []Token{{Text: argv[i], Kind: KindVerb}}, elemCtx{part: PartHead}, false)
	fb.action(argv[i])
	i++
	if g.Sub != "" && i < len(argv) && argv[i] == g.Sub {
		b.elem(argv[i], []Token{{Text: argv[i], Kind: KindVerb}}, elemCtx{part: PartHead}, false)
		fb.action(argv[i])
		i++
	}
	afterDD := false
	for ; i < len(argv); i++ {
		e := argv[i]
		switch {
		case afterDD:
			b.elem(e, textParts(e, KindPath), elemCtx{part: PartTail}, false)
			fb.path(e)
		case e == "--":
			afterDD = true
			b.elem(e, []Token{{Text: e, Kind: KindSep}}, elemCtx{part: PartTail}, false)
		case len(e) > 1 && e[0] == '-':
			i = emitGitFlag(b, fb, r, &g, key, argv, i, &group)
		default:
			kind := KindArg
			if verb.PathArgs && (g.Sub != "add" || e == g.Path) {
				kind = KindPath
			}
			b.elem(e, textParts(e, kind), elemCtx{part: PartHead}, false)
			fb.positional(e, kind, true)
		}
	}
	return finishView(b, fb, argv)
}

// emitGitFlag emits the flag element at argv[i] (and its separate value) and returns the last index used.
func emitGitFlag(b *builder, fb *fieldBuilder, r Renderer, g *GitCmd, key string, argv []string, i int, group *int) int {
	e := argv[i]
	rec, known := g.flags[e]
	canon := strings.TrimLeft(e, "-")
	if known {
		canon = rec.Canon
	}
	*group++
	c := elemCtx{part: PartFlag, group: *group, role: gitRole(canon)}
	switch {
	case known && rec.Attached:
		name, val, _ := strings.Cut(e, "=")
		emitGitOne(b, r, key, name, canon, val, c, textParts(val, KindValue))
		fb.gitFlag(r, key, canon, val, true)
	case known && rec.Next && i+1 < len(argv):
		emitGitOne(b, r, key, e, canon, argv[i+1], c, nil)
		b.elem(argv[i+1], textParts(argv[i+1], KindValue), c, false)
		fb.gitFlag(r, key, canon, argv[i+1], true)
		return i + 1
	default:
		emitGitOne(b, r, key, e, canon, "", c, nil)
		fb.gitFlag(r, key, canon, "", false)
	}
	return i
}

func gitRole(canon string) Role { return roleOf(gitRoles[canon]) }

// emitGitOne emits one flag element: the flag token, and when val parts are given an attached `=value`.
func emitGitOne(b *builder, r Renderer, key, text, canon, val string, c elemCtx, valParts []Token) {
	flag := Token{Text: text, Kind: KindFlag, Flag: canon, Note: noteFor(r.Notes, canon, val, key)}
	parts := []Token{flag}
	whole := text
	if valParts != nil {
		parts = concat(parts, []Token{sepTok("=")}, valParts)
		whole = text + "=" + val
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
