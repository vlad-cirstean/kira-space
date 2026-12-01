package dbmcp

import (
	"fmt"
	"math"
	"slices"
	"time"

	"github.com/itchyny/gojq"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/agentapi"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/keptvars"
	"github.com/kirathecat/kira-studio/internal/secrets"
)

const execKeepMax = 8

// execKeep is the compiled keep map of one exec call: names in order, one jq filter each.
type execKeep struct {
	names []string
	codes map[string]*gojq.Code
}

// compileKeep checks names and filters at call start, before any approval. The error text never carries a value.
func compileKeep(m map[string]string) (*execKeep, error) {
	if len(m) > execKeepMax {
		return nil, fmt.Errorf("keep takes at most %d names; got %d", execKeepMax, len(m))
	}
	k := &execKeep{codes: map[string]*gojq.Code{}}
	for name := range m {
		k.names = append(k.names, name)
	}
	slices.Sort(k.names)
	for _, name := range k.names {
		if err := keptvars.ValidName(name); err != nil {
			return nil, fmt.Errorf("keep name %q: %w", name, err)
		}
		code, err := execcmd.CompileSelect(m[name])
		if err != nil {
			return nil, fmt.Errorf("keep %s: %w", name, err)
		}
		k.codes[name] = code
	}
	return k, nil
}

// keepResult is what a keep pass leaves for the result: what was stored, what was refused, and a mask that
// hides the new values from the rest of the agent's result.
type keepResult struct {
	saved  []keptSummary
	failed []keptFailure
	mask   func(string) string
}

func noMask(s string) string { return s }

// keep stores each filter's value as a secret kept variable. ok false (a non-2xx response, a non-zero exit)
// keeps nothing and says why. origin binds the values to a host ("" binds none).
func (r execRun) keep(body, request, origin string, ok bool, why string) keepResult {
	res := keepResult{mask: noMask}
	k := r.keeps
	if !ok {
		for _, name := range k.names {
			res.failed = append(res.failed, keptFailure{Name: name, Error: why})
		}
		return res
	}
	input, _ := execcmd.SelectInput(body)
	o := originFrom(r.ctx)
	src := keptvars.Source{
		Kind: keptvars.SourceScript, MCP: "exec", Tool: "exec", Request: request,
		Client: o.Client, TaskID: o.TaskID, SessionID: o.SessionID,
	}
	store := r.s.cfg.Kept
	var forms []string
	for _, name := range k.names {
		v, err := execcmd.RunKeep(r.ctx, k.codes[name], input)
		if err != nil {
			res.failed = append(res.failed, keptFailure{Name: name, Error: err.Error()})
			continue
		}
		m, err := store.Put(keptvars.Put{Scope: keptScope(r.ctx), Name: name, Value: v, Secret: true, Source: src, Origin: origin})
		if err != nil {
			res.failed = append(res.failed, keptFailure{Name: name, Error: err.Error()})
			continue
		}
		res.saved = append(res.saved, keptSummary{
			Name: name, Type: m.Type, Items: m.Items, Secret: true,
			ExpiresInSeconds: max(int(math.Ceil(time.Until(m.ExpiresAt).Seconds())), 0),
		})
		forms = append(forms, keptvars.SecretTexts(keptvars.Entry{Meta: keptvars.Meta{Type: m.Type}, Value: v})...)
	}
	if len(forms) > 0 {
		masker := secrets.NewMasker(forms...)
		res.mask = masker.Mask
	}
	return res
}

// remask applies mask to every agent-visible text of a response.
func remask(raw agentapi.Result, mask func(string) string) agentapi.Result {
	raw.Body, raw.StatusText, raw.FinalURL = mask(raw.Body), mask(raw.StatusText), mask(raw.FinalURL)
	hs := make([]agentapi.NameValue, len(raw.Headers))
	for i, h := range raw.Headers {
		hs[i] = agentapi.NameValue{Name: h.Name, Value: mask(h.Value)}
	}
	raw.Headers = hs
	rs := make([]agentapi.Redirect, len(raw.Redirects))
	for i, h := range raw.Redirects {
		rs[i] = agentapi.Redirect{Status: h.Status, URL: mask(h.URL)}
	}
	raw.Redirects = rs
	return raw
}
