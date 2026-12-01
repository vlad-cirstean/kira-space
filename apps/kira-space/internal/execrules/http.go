package execrules

import (
	"errors"
	"fmt"
	"net/url"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
)

// Verdict is the outcome of HTTPPolicy.Decide for a request no deny refused.
type Verdict int

const (
	// VerdictUnmatched: no rule matched and the default is ask; approval settings apply.
	VerdictUnmatched Verdict = iota
	// VerdictAllowed: a rule or the default allows; the request needs no approval.
	VerdictAllowed
	// VerdictAsk: an ask rule matched; the owner is always asked.
	VerdictAsk
)

const curl = "curl"

// HTTPPolicy is the curl view of a Set for agentapi. The zero value asks by default and allows every hop.
type HTTPPolicy struct{ set Set }

// HTTP returns the curl view of s.
func (s Set) HTTP() HTTPPolicy { return HTTPPolicy{set: s} }

func (p HTTPPolicy) decide(method string, u *url.URL) Decision {
	return p.set.Decide(Request{Tool: curl, Verb: method, URL: u, Effect: execcmd.MethodEffect(method)})
}

func hostTarget(method string, u *url.URL) string { return method + " " + u.Scheme + "://" + u.Host }

// AllowsAll reports whether curl has no rules and asks by default: every request and redirect hop passes.
func (p HTTPPolicy) AllowsAll() bool {
	l := p.set.Levels(curl)
	return !p.set.HasRules(curl) && l.Read == execcmd.Ask && l.Write == execcmd.Ask && l.Destructive == execcmd.Ask
}

// Decide judges one request. A deny refuses; an allow (rule or default) returns VerdictAllowed; an ask
// rule returns VerdictAsk; a default ask returns VerdictUnmatched. The error names the method and
// scheme://host only, never path or query.
func (p HTTPPolicy) Decide(method string, u *url.URL) (Verdict, error) {
	d := p.decide(method, u)
	target := hostTarget(method, u)
	switch d.Action {
	case execcmd.Deny:
		if d.Rule != "" {
			return VerdictUnmatched, fmt.Errorf("%s is denied by the curl rule %q", target, d.Rule)
		}
		return VerdictUnmatched, errors.New(target + " is not allowed by the curl rules in Kira Space's Studio MCP settings: " +
			"no rule matches it, and curl " + string(execcmd.MethodEffect(method)) + " requests no rule matches are denied. " +
			p.allowedText() + ". Ask the user to add an allow rule")
	case execcmd.Allow:
		return VerdictAllowed, nil
	}
	if d.Rule != "" {
		return VerdictAsk, nil
	}
	return VerdictUnmatched, nil
}

// CheckHop judges one redirect hop with the request's own method. A deny refuses and an allow follows.
// An ask follows only when the request went through approval (approved) and the hop stays on the host of
// the request, origin, the user approved. An allow-matched request skipped the prompt, so its redirect
// must not leave the hosts the user vetted.
func (p HTTPPolicy) CheckHop(method string, u, origin *url.URL, approved bool) error {
	if p.AllowsAll() {
		return nil
	}
	d := p.decide(method, u)
	target := hostTarget(method, u)
	switch d.Action {
	case execcmd.Allow:
		return nil
	case execcmd.Deny:
		if d.Rule != "" {
			return fmt.Errorf("%s is denied by the curl rule %q", target, d.Rule)
		}
	default:
		if approved {
			if origin != nil && strings.EqualFold(u.Host, origin.Host) {
				return nil
			}
			return errors.New(target + " matches no allow rule in Kira Space's Studio MCP settings, " +
				"and a redirect must stay on the approved host or go to a host an allow rule matches")
		}
	}
	return errors.New(target + " matches no allow rule in Kira Space's Studio MCP settings, " +
		"and a redirect must go to a host an allow rule matches")
}

func (p HTTPPolicy) allowedText() string {
	var parts []string
	for _, c := range p.set.rules {
		if c.rule.Tool != curl || c.rule.Action != execcmd.Allow {
			continue
		}
		verbs := "any method"
		if !c.anyVerb {
			verbs = strings.Join(c.rule.Verbs, ", ")
		}
		parts = append(parts, verbs+" on "+strings.Join(c.rule.Targets, ", "))
	}
	if len(parts) == 0 {
		return "Allowed: nothing, there is no allow rule"
	}
	return "Allowed: " + strings.Join(parts, "; ")
}
