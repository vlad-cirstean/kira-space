// Package execrules is the one rule model every exec CLI shares: allow, ask or deny a command by
// tool, verb, target and effect, with a stored default per tool and effect.
package execrules

import (
	"fmt"
	"net/url"
	"regexp"
	"slices"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/apiaccess"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
)

const (
	maxRules   = 100
	maxTargets = 50
	anyToken   = "*"
)

var reName = regexp.MustCompile(`^[A-Za-z0-9@._:/*-]+$`)

// ValidUnknown reports whether v is a dbMcp.execUnknown value: ask or deny.
func ValidUnknown(v string) bool { return v == string(execcmd.Ask) || v == string(execcmd.Deny) }

// Rule is one stored rule. Verbs, Targets and Effects each hold "*" or entries of that tool's vocabulary.
type Rule struct {
	Action  execcmd.Action `json:"action"`
	Tool    string         `json:"tool"`
	Verbs   []string       `json:"verbs"`
	Targets []string       `json:"targets"`
	Effects []string       `json:"effects"`
}

// Request is one command to judge. URL serves host-kind tools, Target name-kind tools.
type Request struct {
	Tool, Verb, Target string
	URL                *url.URL
	Effect             execcmd.Effect
}

// Decision is the outcome of Decide. Rule is the matching rule as text, empty when a default decided.
type Decision struct {
	Action execcmd.Action
	Rule   string
}

type compiled struct {
	rule      Rule
	hosts     []apiaccess.HostRule
	anyTarget bool
	anyVerb   bool
	anyEffect bool
}

// Set is a validated rule list plus stored defaults. The zero value has no rules and built-in defaults.
type Set struct {
	rules    []compiled
	defaults map[string]execcmd.Levels
}

// Compile validates rules and defaults. Errors name the 1-based rule and the bad value.
func Compile(rules []Rule, defaults map[string]execcmd.Levels) (Set, error) {
	if len(rules) > maxRules {
		return Set{}, fmt.Errorf("at most %d rules, got %d", maxRules, len(rules))
	}
	s := Set{defaults: defaults}
	for tool, l := range defaults {
		if _, ok := execcmd.Lookup(tool); !ok {
			return Set{}, fmt.Errorf("defaults: tool %q is not an exec tool", tool)
		}
		if !l.Valid() {
			return Set{}, fmt.Errorf("defaults for %s: each level must be allow, ask or deny", tool)
		}
	}
	for i, r := range rules {
		c, err := compileRule(r)
		if err != nil {
			return Set{}, fmt.Errorf("rule %d: %w", i+1, err)
		}
		s.rules = append(s.rules, c)
	}
	return s, nil
}

func compileRule(r Rule) (compiled, error) {
	c := compiled{rule: r}
	if !r.Action.Valid() {
		return c, fmt.Errorf("action %q: must be allow, ask or deny", r.Action)
	}
	e, ok := execcmd.Lookup(r.Tool)
	if !ok {
		return c, fmt.Errorf("tool %q: not an exec tool", r.Tool)
	}
	var err error
	if c.anyVerb, err = checkList("verbs", r.Verbs, e.RuleVerbs()); err != nil {
		return c, err
	}
	effects := make([]string, len(execcmd.AllEffects))
	for i, ef := range execcmd.AllEffects {
		effects[i] = string(ef)
	}
	if c.anyEffect, err = checkList("effects", r.Effects, effects); err != nil {
		return c, err
	}
	if len(r.Targets) < 1 || len(r.Targets) > maxTargets {
		return c, fmt.Errorf("needs 1 to %d targets, got %d", maxTargets, len(r.Targets))
	}
	for _, t := range r.Targets {
		if t == anyToken {
			c.anyTarget = true
			continue
		}
		switch e.Target {
		case execcmd.TargetHost:
			hr, err := apiaccess.ParseHostRule(t)
			if err != nil || hr.HTTP {
				return c, fmt.Errorf("target %q: not a host, host:port, *.domain or * entry", t)
			}
			c.hosts = append(c.hosts, hr)
		default:
			if !reName.MatchString(t) {
				return c, fmt.Errorf("target %q: allowed characters are letters, digits and @ . _ : / * -", t)
			}
		}
	}
	return c, nil
}

// checkList accepts "*" alone or 1..len(vocab) distinct members of vocab.
func checkList(what string, got, vocab []string) (any bool, err error) {
	if len(got) == 1 && got[0] == anyToken {
		return true, nil
	}
	if len(got) < 1 || len(got) > len(vocab) {
		return false, fmt.Errorf("needs * or 1 to %d %s, got %d", len(vocab), what, len(got))
	}
	seen := map[string]bool{}
	for _, v := range got {
		if !slices.Contains(vocab, v) {
			return false, fmt.Errorf("%s %q: must be * alone or one of %s", strings.TrimSuffix(what, "s"), v, strings.Join(vocab, ", "))
		}
		if seen[v] {
			return false, fmt.Errorf("%s %q: listed twice", strings.TrimSuffix(what, "s"), v)
		}
		seen[v] = true
	}
	return false, nil
}

func (c compiled) matches(r Request) bool {
	if c.rule.Tool != r.Tool {
		return false
	}
	if !c.anyVerb && !slices.Contains(c.rule.Verbs, r.Verb) {
		return false
	}
	if !c.anyEffect && !slices.Contains(c.rule.Effects, string(r.Effect)) {
		return false
	}
	return c.matchesTarget(r)
}

func (c compiled) matchesTarget(r Request) bool {
	if c.anyTarget {
		return true
	}
	if len(c.hosts) > 0 {
		if r.URL == nil {
			return false
		}
		for _, h := range c.hosts {
			if h.MatchesHost(r.URL) {
				return true
			}
		}
		return false
	}
	for _, t := range c.rule.Targets {
		if globMatch(t, r.Target) {
			return true
		}
	}
	return false
}

// String is the rule as shown to the agent and the owner, for example "deny kubectl delete on kind-dev (write)".
func (c compiled) String() string {
	verbs := "any verb"
	if !c.anyVerb {
		verbs = strings.Join(c.rule.Verbs, ", ")
	}
	s := string(c.rule.Action) + " " + c.rule.Tool + " " + verbs + " on " + strings.Join(c.rule.Targets, ", ")
	if !c.anyEffect {
		s += " (" + strings.Join(c.rule.Effects, ", ") + ")"
	}
	return s
}

// globMatch matches s against pattern p where * is any run of characters, "/" included.
func globMatch(p, s string) bool {
	if !strings.Contains(p, "*") {
		return p == s
	}
	parts := strings.Split(p, "*")
	if !strings.HasPrefix(s, parts[0]) {
		return false
	}
	s = s[len(parts[0]):]
	last := parts[len(parts)-1]
	for _, mid := range parts[1 : len(parts)-1] {
		i := strings.Index(s, mid)
		if i < 0 {
			return false
		}
		s = s[i+len(mid):]
	}
	return strings.HasSuffix(s, last)
}

// Levels returns the default actions for tool: stored, else the entry's built-in.
func (s Set) Levels(tool string) execcmd.Levels {
	if l, ok := s.defaults[tool]; ok {
		return l
	}
	if e, ok := execcmd.Lookup(tool); ok {
		return e.Defaults
	}
	return execcmd.Levels{Read: execcmd.Deny, Write: execcmd.Deny, Destructive: execcmd.Deny}
}

// Decide judges one request: any matching deny refuses, else any matching allow allows, else any
// matching ask asks, else the default for the tool and effect decides. Rule order never matters.
func (s Set) Decide(r Request) Decision {
	var allow, ask string
	var haveAllow, haveAsk bool
	for _, c := range s.rules {
		if !c.matches(r) {
			continue
		}
		switch c.rule.Action {
		case execcmd.Deny:
			return Decision{Action: execcmd.Deny, Rule: c.String()}
		case execcmd.Allow:
			if !haveAllow {
				allow, haveAllow = c.String(), true
			}
		case execcmd.Ask:
			if !haveAsk {
				ask, haveAsk = c.String(), true
			}
		}
	}
	switch {
	case haveAllow:
		return Decision{Action: execcmd.Allow, Rule: allow}
	case haveAsk:
		return Decision{Action: execcmd.Ask, Rule: ask}
	}
	return Decision{Action: s.Levels(r.Tool).For(r.Effect)}
}

// HasRules reports whether any rule names tool.
func (s Set) HasRules(tool string) bool {
	return slices.ContainsFunc(s.rules, func(c compiled) bool { return c.rule.Tool == tool })
}

// DeniesOutside judges a raw command of a registered tool, whose verb and target were read lexically: it is
// destructive, an empty verb matches any verb, and an unreadable target matches any target. Only a deny
// counts; an allow or ask never turns a raw command silent, since the raw card always asks.
func (s Set) DeniesOutside(tool, verb, target string, targetKnown bool) (Decision, bool) {
	req := Request{Tool: tool, Verb: verb, Target: target, Effect: execcmd.Destructive}
	for _, c := range s.rules {
		switch {
		case c.rule.Action != execcmd.Deny || c.rule.Tool != tool:
		case verb != "" && !c.anyVerb && !slices.Contains(c.rule.Verbs, verb):
		case !c.anyEffect && !slices.Contains(c.rule.Effects, string(execcmd.Destructive)):
		case targetKnown && !c.matchesTarget(req):
		default:
			return Decision{Action: execcmd.Deny, Rule: c.String()}, true
		}
	}
	if targetKnown {
		d := s.Decide(req)
		return d, d.Action == execcmd.Deny
	}
	if s.Levels(tool).Destructive == execcmd.Deny {
		return Decision{Action: execcmd.Deny}, true
	}
	return Decision{}, false
}
