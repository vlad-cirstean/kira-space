package execcmd

import (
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

// Detail is one labelled line on the approval card.
type Detail struct {
	Label string `json:"label"`
	Value string `json:"value"`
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
}

// Result is one rendered command.
type Result struct {
	Binary  string     `json:"binary"`
	Effect  Effect     `json:"effect"`
	Summary string     `json:"summary"`
	Details []Detail   `json:"details,omitempty"`
	Argv    []string   `json:"argv"`
	Context string     `json:"context,omitempty"`   // kubectl --context
	Host    string     `json:"host,omitempty"`      // curl host
	Curl    *CurlReq   `json:"curl,omitempty"`      // curl only
	Prompt  bool       `json:"prompt,omitempty"`    // always asks, whatever the cluster setting
	Alone   bool       `json:"alone,omitempty"`     // must be the whole script (no pipe, no &&)
	Redirs  []Redirect `json:"redirects,omitempty"` // file redirects, already checked
}

// RenderCtx carries what a renderer needs beyond argv.
type RenderCtx struct {
	Worktree string
}

// Flag defines one flag of a renderer. Meta empty means boolean.
type Flag struct {
	Long, Short string
	Meta        string
	Enum        []string
	Pattern     *regexp.Regexp
	Repeat      bool
	Hide        bool // accepted, left out of the grammar text
}

func (f Flag) isBool() bool { return f.Meta == "" }

func (f Flag) display() string {
	n := "--" + f.Long
	if f.Short != "" {
		n = "-" + f.Short
	}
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
	Args   string   // grammar text for positionals
	Flags  []string // Long names allowed beyond the renderer's Global
	Min    int      // positionals after the verb words
	Max    int      // -1 unlimited
}

// Renderer is one binary's table.
type Renderer struct {
	Binary string
	Global []string // Long names allowed on every verb
	Flags  []Flag
	Verbs  []Verb
	Note   string // grammar text the tables cannot express
	Render func(argv []string, rc RenderCtx) (Result, error)
}

func (r Renderer) flag(long string) (Flag, bool) {
	i := slices.IndexFunc(r.Flags, func(f Flag) bool { return f.Long == long })
	if i < 0 {
		return Flag{}, false
	}
	return r.Flags[i], true
}

// Renderers holds the supported binaries.
var Renderers = map[string]Renderer{}

// Registered after the per-binary init funcs set Render (file order: curl, kubectl, table).
func init() {
	Renderers["kubectl"] = kubectlRenderer
	Renderers["curl"] = curlRenderer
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
	var p Parsed
	byLong := map[string]Flag{}
	byShort := map[string]Flag{}
	for _, f := range r.Flags {
		byLong[f.Long] = f
		if f.Short != "" {
			byShort[f.Short] = f
		}
	}
	add := func(f Flag, v string) error {
		if !f.isBool() {
			if len(f.Enum) > 0 && !slices.Contains(f.Enum, v) {
				return r.deny("--%s must be one of %s, got %q", f.Long, strings.Join(f.Enum, "|"), v)
			}
			if f.Pattern != nil && !f.Pattern.MatchString(v) {
				return r.deny("--%s value %q is not accepted", f.Long, v)
			}
		}
		if !f.Repeat && p.Has(f.Long) {
			return r.deny("--%s given twice", f.Long)
		}
		p.Flags = append(p.Flags, FlagVal{f, v})
		return nil
	}
	for i := 0; i < len(args); i++ {
		a := args[i]
		switch {
		case a == "--":
			p.Pos = append(p.Pos, args[i+1:]...)
			return p, nil
		case strings.HasPrefix(a, "--"):
			name, val, hasVal := strings.Cut(a[2:], "=")
			f, ok := byLong[name]
			if !ok {
				return p, r.deny("unknown flag %q", a)
			}
			if f.isBool() {
				if hasVal {
					return p, r.deny("flag --%s takes no value", name)
				}
			} else if !hasVal {
				if i+1 >= len(args) {
					return p, r.deny("flag --%s needs a value", name)
				}
				i++
				val = args[i]
			}
			if err := add(f, val); err != nil {
				return p, err
			}
		case len(a) > 1 && a[0] == '-':
			cluster := a[1:]
			for j := 0; j < len(cluster); j++ {
				f, ok := byShort[string(cluster[j])]
				if !ok {
					return p, r.deny("unknown flag %q", a)
				}
				if f.isBool() {
					if err := add(f, ""); err != nil {
						return p, err
					}
					continue
				}
				val := cluster[j+1:]
				if val == "" {
					if i+1 >= len(args) {
						return p, r.deny("flag -%s needs a value", f.Short)
					}
					i++
					val = args[i]
				}
				if err := add(f, val); err != nil {
					return p, err
				}
				break
			}
		default:
			p.Pos = append(p.Pos, a)
		}
	}
	return p, nil
}

// deny builds a grammar refusal for this binary.
func (r Renderer) deny(format string, a ...any) *Refusal {
	return &Refusal{Code: "grammar", Msg: fmt.Sprintf(format, a...), Binary: r.Binary, Escapable: true}
}

// checkFlags refuses a flag the matched verb does not allow.
func (r Renderer) checkFlags(p Parsed, v Verb) error {
	for _, f := range p.Flags {
		if !slices.Contains(r.Global, f.Flag.Long) && !slices.Contains(v.Flags, f.Flag.Long) {
			return r.deny("flag --%s is not allowed for %s", f.Flag.Long, strings.Join(append([]string{v.Names[0]}, v.Subs...), "|"))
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
			return Verb{}, nil, r.deny("wrong number of arguments for %s", pos[0])
		}
		return v, rest, nil
	}
	return Verb{}, nil, r.deny("subcommand %q is not supported", strings.Join(pos[:min(len(pos), 2)], " "))
}
