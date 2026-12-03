package execcmd

import (
	"errors"
	"fmt"
	"regexp"
	"slices"
	"strings"
)

// Effect ranks what a command can do. Order matters: read < write < destructive.
type Effect string

const (
	Read        Effect = "read"
	Write       Effect = "write"
	Destructive Effect = "destructive"
)

func (e Effect) rank() int {
	switch e {
	case Read:
		return 0
	case Write:
		return 1
	case Destructive:
		return 2
	}
	return -1
}

// Valid reports whether e is one of the three effects.
func (e Effect) Valid() bool { return e.rank() >= 0 }

// MaxEffect returns the higher of a and b.
func MaxEffect(a, b Effect) Effect {
	if b.rank() > a.rank() {
		return b
	}
	return a
}

// Header is one curl request header.
type Header struct {
	Name  string `json:"name"`
	Value string `json:"value"`
}

// CurlReq is the request a curl command asks for; the caller sends it, execcmd never does.
type CurlReq struct {
	Method  string   `json:"method"`
	URL     string   `json:"url"`
	Headers []Header `json:"headers,omitempty"`
	Body    string   `json:"body,omitempty"`
	// Form holds --data-urlencode and -F fields, sent urlencoded.
	Form []Header `json:"form,omitempty"`
	// Follow is -L; TimeoutSeconds is --max-time and MaxResponseBytes --max-filesize (0: default).
	Follow           bool `json:"follow,omitempty"`
	TimeoutSeconds   int  `json:"timeoutSeconds,omitempty"`
	MaxResponseBytes int  `json:"maxResponseBytes,omitempty"`
}

// Result is one rendered command.
type Result struct {
	Binary  string     `json:"binary"`
	Verb    string     `json:"verb,omitempty"` // kubectl verb word, curl method: the rule verb
	Effect  Effect     `json:"effect"`
	Facts   []Note     `json:"facts,omitempty"` // consequences derived from the command's inputs
	Argv    []string   `json:"argv"`
	Context string     `json:"context,omitempty"`   // kubectl and docker --context
	Repo    string     `json:"repo,omitempty"`      // gh HOST/OWNER/REPO
	Host    string     `json:"host,omitempty"`      // curl host
	Curl    *CurlReq   `json:"curl,omitempty"`      // curl only
	Prompt  bool       `json:"prompt,omitempty"`    // always asks, whatever the cluster setting
	Secrets bool       `json:"secrets,omitempty"`   // kubectl get of Secrets: JSON output is redacted
	Redirs  []Redirect `json:"redirects,omitempty"` // file redirects, already checked
}

// RuleTarget is what exec rules match: the context, else the repository.
func (r Result) RuleTarget() string {
	if r.Context != "" {
		return r.Context
	}
	return r.Repo
}

// RenderCtx carries what a renderer needs beyond argv.
type RenderCtx struct {
	Worktree string
}

// Rank is a flag field's band on the approval card, in card order after the action and positionals: what
// narrows the target, the main input, what changes the outcome or risk, then the quieter options.
type Rank string

const (
	RankSubject Rank = "subject"     // positionals: what the command acts on
	RankTarget  Rank = "target"      // flags that select or scope the target
	RankInput   Rank = "input"       // the main input: inner command, replicas, message, merge method
	RankEffect  Rank = "effect"      // changes outcome or risk: force, delete, skip a check, dry run
	RankEnv     Rank = "environment" // networking and environment
	RankStorage Rank = "storage"     // mounts and redirect files
	RankOutput  Rank = "output"      // output and display
	RankMisc    Rank = "misc"        // minor options
)

// rankAction is the band of the verb words; it is not a flag rank.
const rankAction Rank = "action"

// rankOrder lists the bands in card order.
var rankOrder = [...]Rank{rankAction, RankSubject, RankTarget, RankInput, RankEffect, RankEnv, RankStorage, RankOutput, RankMisc}

func (r Rank) index() int { return slices.Index(rankOrder[:], r) }

// Shape says how the card splits a flag's value into tokens; the zero value is one plain value.
type Shape string

const (
	ShapePath   Shape = "path"   // a file path
	ShapeKV     Shape = "kv"     // KEY=VALUE
	ShapeMount  Shape = "mount"  // SRC:DST[:mode]
	ShapeHeader Shape = "header" // Name: value
	ShapeBody   Shape = "body"   // a request body
	ShapePort   Shape = "port"   // [IP:][HOST:]CONTAINER[/proto]
	ShapeKind   Shape = "kind"   // kubectl kind words and kind/name
)

// Tone grades a note's consequence for the card: its colour and glyph. Empty is neutral.
type Tone string

const (
	ToneOK    Tone = "ok"
	ToneWarn  Tone = "warn"
	ToneError Tone = "error"
)

// Flag defines one flag of a renderer. Meta empty means boolean.
type Flag struct {
	Long, Short string
	Meta        string
	Enum        []string
	Pattern     *regexp.Regexp
	Repeat      bool
	Rank        Rank
	Shape       Shape
	// Field is the card field id the flag fills; empty means camelCase of Long, FieldNone means no field (the
	// header or another view shows it). Flags sharing an id merge into one field.
	Field string
	// Choice: a boolean flag whose value is its long name, in a field shared with its alternatives
	// (`--squash` in mergeMethod shows `squash`). Needs Field; a Field alone is a rename.
	Choice bool
}

// FlagNote is one consequence note on a flag. Long names the flag (the renderer's, or for an outside-only
// note any spelling a lexical match finds, with Short as its short letter). Value, when set, must match
// the flag's value. Verbs limits it to verb keys ("run", "pr merge"). Text is one short sentence.
type FlagNote struct {
	Long, Short string
	Value       *regexp.Regexp
	Verbs       []string
	Text        string
	Tone        Tone
}

func (f Flag) isBool() bool { return f.Meta == "" }

// name is the flag as written: the short form when it has one.
func (f Flag) name() string {
	if f.Short != "" {
		return "-" + f.Short
	}
	return "--" + f.Long
}

func (f Flag) display() string {
	n := f.name()
	if f.isBool() {
		return n
	}
	if len(f.Enum) > 0 {
		return n + " " + strings.Join(f.Enum, "|")
	}
	return n + " " + f.Meta
}

// Verb is one allowed subcommand shape: first positional in Names, then one of Subs when set.
type Verb struct {
	Names  []string
	Subs   []string
	Effect Effect
	Args   string // grammar text for positionals
	// Pos names the card field of each positional after the verb words; the last entry repeats.
	Pos   []string
	Flags []string // Long names allowed beyond the renderer's Global
	// Need groups flag longs, exactly one of each group must be given; every member is also in Flags.
	Need [][]string
	Min  int // positionals after the verb words
	Max  int // -1 unlimited
	// PathArgs: the positionals are paths (the card marks them so).
	PathArgs bool
	// Inner: flags stop after the first positional; the rest is a command that runs inside (docker run, exec).
	Inner bool
}

// Renderer is one binary's table.
type Renderer struct {
	Binary string
	Global []string // Long names allowed on every verb
	Flags  []Flag
	Verbs  []Verb
	Note   string // grammar text the tables cannot express
	// Pos is the positional field list of a renderer without verbs (curl: FieldNone for the URL).
	Pos []string
	// Notes explain consequential flags on the card; OutsideNotes only apply to a command no table covers.
	Notes, OutsideNotes []FlagNote
	// Split: global flags, then the verb words, then the verb's own flags (docker, gh), as split parses.
	Split  bool
	Render func(argv []string, rc RenderCtx) (Result, error)
	// onFlag, set only by the command view, sees every accepted flag; args is the slice being scanned.
	onFlag func(args []string, at, valAt int, f Flag, val string)
}

func (r Renderer) flag(long string) (Flag, bool) {
	i := slices.IndexFunc(r.Flags, func(f Flag) bool { return f.Long == long })
	if i < 0 {
		return Flag{}, false
	}
	return r.Flags[i], true
}

// FlagVal is one parsed flag occurrence.
type FlagVal struct {
	Flag  Flag
	Value string
}

// Parsed is argv split into positionals and flags.
type Parsed struct {
	Pos   []string
	Flags []FlagVal
}

// Get returns the last value of flag long.
func (p Parsed) Get(long string) (string, bool) {
	for i := len(p.Flags) - 1; i >= 0; i-- {
		if p.Flags[i].Flag.Long == long {
			return p.Flags[i].Value, true
		}
	}
	return "", false
}

// Has reports whether flag long appeared.
func (p Parsed) Has(long string) bool { _, ok := p.Get(long); return ok }

// All returns every value of flag long in order.
func (p Parsed) All(long string) []string {
	var out []string
	for _, f := range p.Flags {
		if f.Flag.Long == long {
			out = append(out, f.Value)
		}
	}
	return out
}

// parseFlags splits args (without argv[0]) by the renderer's flag table. Values are checked
// against the flag's enum or pattern; repeated non-Repeat flags are refused.
func (r Renderer) parseFlags(args []string) (Parsed, error) {
	p, _, err := r.parseUntil(args, 0)
	return p, err
}

// flagScan is the state of one parseUntil run.
type flagScan struct {
	r       Renderer
	p       Parsed
	byLong  map[string]Flag
	byShort map[string]Flag
}

// saw reports one accepted flag to the renderer's onFlag hook (the card's command view): at is the arg that
// holds the flag, valAt the arg that holds its value (at for `--x=v`, -1 for a boolean).
func (sc *flagScan) saw(args []string, at, valAt int, f Flag, val string) {
	if sc.r.onFlag != nil {
		sc.r.onFlag(args, at, valAt, f, val)
	}
}

// add records one flag value after checking it against the flag's enum, pattern and repeat rule.
func (sc *flagScan) add(f Flag, v string) error {
	if !f.isBool() {
		if len(f.Enum) > 0 && !slices.Contains(f.Enum, v) {
			return sc.r.deny("--%s must be one of %s", f.Long, strings.Join(f.Enum, "|"))
		}
		if f.Pattern != nil && !f.Pattern.MatchString(v) {
			return sc.r.deny("--%s value is not accepted", f.Long)
		}
	}
	if !f.Repeat && sc.p.Has(f.Long) {
		return sc.r.deny("--%s given twice", f.Long)
	}
	sc.p.Flags = append(sc.p.Flags, FlagVal{f, v})
	return nil
}

// long handles `--name` or `--name=value` at args[i] and returns the index of the last arg it used.
func (sc *flagScan) long(args []string, i int) (int, error) {
	at, valAt := i, -1
	name, val, hasVal := strings.Cut(args[i][2:], "=")
	f, ok := sc.byLong[name]
	if !ok {
		return i, sc.r.deny("unknown flag --%s", name)
	}
	switch {
	case f.isBool() && hasVal:
		return i, sc.r.deny("flag --%s takes no value", name)
	case !f.isBool() && !hasVal:
		if i+1 >= len(args) {
			return i, sc.r.deny("flag --%s needs a value", name)
		}
		i++
		val = args[i]
		valAt = i
	case hasVal:
		valAt = at
	}
	if err := sc.add(f, val); err != nil {
		return i, err
	}
	sc.saw(args, at, valAt, f, val)
	return i, nil
}

// short handles one short flag `-n` at args[i] and returns the last index used. Clusters (`-lA`) and attached
// values (`-n3`) are refused: each flag is its own word.
func (sc *flagScan) short(args []string, i int) (int, error) {
	a := args[i]
	if len(a) > 2 {
		if hint := sc.splitHint(a[1:]); hint != "" {
			return i, sc.r.deny("%q: write each flag as its own word (%s)", a, hint)
		}
		return i, sc.r.deny("unknown flag %s", a)
	}
	f, ok := sc.byShort[a[1:]]
	if !ok {
		return i, sc.r.deny("unknown flag %s", a)
	}
	if f.isBool() {
		if err := sc.add(f, ""); err != nil {
			return i, err
		}
		sc.saw(args, i, -1, f, "")
		return i, nil
	}
	if i+1 >= len(args) {
		return i, sc.r.deny("flag %s needs a value", a)
	}
	if err := sc.add(f, args[i+1]); err != nil {
		return i, err
	}
	sc.saw(args, i, i+1, f, args[i+1])
	return i + 1, nil
}

// splitHint spells a cluster such as `Aoyaml` as separate words (-A -o yaml); empty when a letter is unknown.
func (sc *flagScan) splitHint(cluster string) string {
	var out []string
	for j := 0; j < len(cluster); j++ {
		f, ok := sc.byShort[string(cluster[j])]
		if !ok {
			return ""
		}
		out = append(out, "-"+f.Short)
		if !f.isBool() {
			val := cluster[j+1:]
			if val == "" {
				val = f.Meta
			}
			return strings.Join(append(out, val), " ")
		}
	}
	return strings.Join(out, " ")
}

// parseUntil is parseFlags that stops after the n-th positional and returns the remaining args
// verbatim (n <= 0 parses everything). `--` is refused.
func (r Renderer) parseUntil(args []string, n int) (Parsed, []string, error) {
	sc := &flagScan{r: r, byLong: map[string]Flag{}, byShort: map[string]Flag{}}
	for _, f := range r.Flags {
		sc.byLong[f.Long] = f
		if f.Short != "" {
			sc.byShort[f.Short] = f
		}
	}
	var err error
	for i := 0; i < len(args); i++ {
		a := args[i]
		switch {
		case a == "--":
			return sc.p, nil, r.deny("%q: not used by %s", "--", r.Binary)
		case strings.HasPrefix(a, "--"):
			i, err = sc.long(args, i)
		case len(a) > 1 && a[0] == '-':
			i, err = sc.short(args, i)
		default:
			sc.p.Pos = append(sc.p.Pos, a)
			if n > 0 && len(sc.p.Pos) == n {
				return sc.p, args[i+1:], nil
			}
		}
		if err != nil {
			return sc.p, nil, err
		}
	}
	return sc.p, nil, nil
}

// deny builds a grammar refusal for this binary.
func (r Renderer) deny(format string, a ...any) *Refusal {
	return &Refusal{Code: "grammar", Msg: fmt.Sprintf(format, a...), Binary: r.Binary, Escapable: true}
}

// denyVerb is deny for a refusal that knows the verb: it quotes that verb's grammar.
func (r Renderer) denyVerb(v Verb, format string, a ...any) *Refusal {
	ref := r.deny(format, a...)
	ref.Form = verbForm(r, v)
	return ref
}

// withForm adds v's grammar to an escapable refusal that quotes none yet.
func (r Renderer) withForm(v Verb, err error) error {
	var ref *Refusal
	if errors.As(err, &ref) && ref.Escapable && ref.Form == "" {
		ref.Form = verbForm(r, v)
	}
	return err
}

// withFlags returns r limited to the flags whose Long is in longs.
func (r Renderer) withFlags(longs ...string) Renderer {
	rr := r
	rr.Flags = nil
	for _, f := range r.Flags {
		if slices.Contains(longs, f.Long) {
			rr.Flags = append(rr.Flags, f)
		}
	}
	return rr
}

// forVerb returns r limited to the flags v allows, so a short letter may mean different flags per verb.
func (r Renderer) forVerb(v Verb) Renderer {
	return r.withFlags(append(slices.Clone(r.Global), v.Flags...)...)
}

// lookup finds the verb for a first word and, for grouped verbs, a second word; no argument checks.
func (r Renderer) lookup(word, sub string) (Verb, bool) {
	for _, v := range r.Verbs {
		if slices.Contains(v.Names, word) && (len(v.Subs) == 0 || slices.Contains(v.Subs, sub)) {
			return v, true
		}
	}
	return Verb{}, false
}

// hasSubs reports whether word starts grouped verbs that need a second word.
func (r Renderer) hasSubs(word string) bool {
	return slices.ContainsFunc(r.Verbs, func(v Verb) bool { return len(v.Subs) > 0 && slices.Contains(v.Names, word) })
}

// verbSplit is argv cut at the verb: the matched Verb, its words, the global flags seen so far and the rest.
type verbSplit struct {
	Verb      Verb
	Word, Sub string
	Global    Parsed
	Rest      []string
}

// split finds the verb at the head of args (flags before it must be global). pre may refuse a word or word+sub
// (sub is "" on its first call) before the verb is looked up.
func (r Renderer) split(args []string, pre func(word, sub string) error) (verbSplit, error) {
	global := r.withFlags(r.Global...)
	gp, rest, err := global.parseUntil(args, 1)
	if err != nil {
		return verbSplit{}, err
	}
	if len(gp.Pos) == 0 {
		return verbSplit{}, r.deny("missing subcommand")
	}
	sp := verbSplit{Word: gp.Pos[0], Global: gp}
	if err := pre(sp.Word, ""); err != nil {
		return verbSplit{}, err
	}
	if r.hasSubs(sp.Word) {
		var subp Parsed
		if subp, rest, err = global.parseUntil(rest, 1); err != nil {
			return verbSplit{}, err
		}
		if len(subp.Pos) == 0 {
			return verbSplit{}, r.deny("%s needs a subcommand", sp.Word)
		}
		sp.Sub = subp.Pos[0]
		sp.Global.Flags = append(sp.Global.Flags, subp.Flags...)
		if err := pre(sp.Word, sp.Sub); err != nil {
			return verbSplit{}, err
		}
	}
	v, ok := r.lookup(sp.Word, sp.Sub)
	if !ok {
		return verbSplit{}, r.deny("subcommand %q is not supported", strings.TrimSpace(sp.Word+" "+sp.Sub))
	}
	sp.Verb, sp.Rest = v, rest
	return sp, nil
}

// finish merges the global flags into p, checks the positionals against the verb and returns those after the verb words.
func (r Renderer) finish(sp verbSplit, p Parsed) (Parsed, []string, error) {
	p.Flags = append(slices.Clone(sp.Global.Flags), p.Flags...)
	for _, f := range r.Flags {
		if !f.Repeat && len(p.All(f.Long)) > 1 {
			return p, nil, r.denyVerb(sp.Verb, "--%s given twice", f.Long)
		}
	}
	pos := []string{sp.Word}
	if sp.Sub != "" {
		pos = append(pos, sp.Sub)
	}
	_, args, err := r.match(append(pos, p.Pos...))
	if err != nil {
		return p, nil, err
	}
	key := strings.TrimSpace(sp.Word + " " + sp.Sub)
	return p, args, r.checkFlags(p, sp.Verb, key)
}

// worktreePath checks a path argument is a plain path inside the worktree; stdin, URLs and remote
// build contexts are refused.
func worktreePath(r Renderer, what, path string, rc RenderCtx) (string, error) {
	if path == "-" || strings.Contains(path, "://") || strings.HasPrefix(path, "git@") || strings.HasPrefix(path, "github.com/") {
		return "", r.deny("%s must be a path in the worktree, not stdin or a URL", what)
	}
	if rc.Worktree == "" {
		return "", r.deny("%s paths need a session worktree", what)
	}
	abs, err := InsideWorktree(rc.Worktree, path)
	if err != nil {
		return "", r.deny("%s %q: %v", what, path, err)
	}
	return abs, nil
}

// noTemplates refuses a token holding {{: variables resolve only in curl.
func noTemplates(r Renderer, argv []string) error {
	for _, a := range argv {
		if strings.Contains(a, "{{") {
			return r.deny("{{variables}} resolve only in curl")
		}
	}
	return nil
}

// credential is the non-escapable refusal for a command that touches a CLI's own credentials.
func credential(binary, what string) *Refusal {
	return &Refusal{Code: "credential", Binary: binary, Msg: fmt.Sprintf("exec refused: %s touches %s's credentials; Kira never runs it. Nothing ran.", what, binary)}
}

// checkFlags refuses a flag the matched verb does not allow and enforces its Need groups. key names the
// verb in the refusal text ("pr merge").
func (r Renderer) checkFlags(p Parsed, v Verb, key string) error {
	for _, f := range p.Flags {
		if !slices.Contains(r.Global, f.Flag.Long) && !slices.Contains(v.Flags, f.Flag.Long) {
			return r.denyVerb(v, "flag %s is not allowed for %s", f.Flag.name(), key)
		}
	}
	for _, group := range v.Need {
		var names []string
		given := 0
		for _, long := range group {
			f, _ := r.flag(long)
			names = append(names, f.name())
			if p.Has(long) {
				given++
			}
		}
		switch {
		case given == 0 && len(group) == 1:
			return r.denyVerb(v, "%s needs %s", key, names[0])
		case given == 0:
			return r.denyVerb(v, "%s needs one of %s", key, strings.Join(names, ", "))
		case given > 1:
			return r.denyVerb(v, "%s takes only one of %s", key, strings.Join(names, ", "))
		}
	}
	return nil
}

// match finds the verb for the positionals and returns it with the positionals after its words.
func (r Renderer) match(pos []string) (Verb, []string, error) {
	if len(pos) == 0 {
		return Verb{}, nil, r.deny("missing subcommand")
	}
	for _, v := range r.Verbs {
		if !slices.Contains(v.Names, pos[0]) {
			continue
		}
		rest := pos[1:]
		if len(v.Subs) > 0 {
			if len(rest) == 0 || !slices.Contains(v.Subs, rest[0]) {
				continue
			}
			rest = rest[1:]
		}
		if len(rest) < v.Min || (v.Max >= 0 && len(rest) > v.Max) {
			return Verb{}, nil, r.denyVerb(v, "wrong number of arguments for %s", pos[0])
		}
		return v, rest, nil
	}
	return Verb{}, nil, r.deny("subcommand %q is not supported", strings.Join(pos[:min(len(pos), 2)], " "))
}
