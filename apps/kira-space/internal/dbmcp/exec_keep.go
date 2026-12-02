package dbmcp

import (
	"context"
	"fmt"
	"slices"

	"github.com/itchyny/gojq"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/agentapi"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/keptvars"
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

// keepResult is what a keep pass leaves for the result: the values staged until the result is final, what
// was refused, and a mask that hides the new values from the rest of the agent's result.
type keepResult struct {
	staged *keptRun
	failed []keptFailure
	mask   func(string) string
	// src and origin are what the staged values are stored with.
	src    keptvars.Source
	origin string
}

func noMask(s string) string { return s }

// keep stages each filter's value as a secret kept variable (exec); deliver stores them once the result is final,
// so a withheld result keeps nothing. ok false (a non-2xx response, a non-zero exit) keeps nothing and says
// why. origin binds the values to a host ("" binds none).
func (r execRun) keep(body, request, origin string, ok bool, why string) keepResult {
	res := keepResult{mask: noMask, origin: origin}
	k := r.keeps
	if !ok {
		for _, name := range k.names {
			res.failed = append(res.failed, keptFailure{Name: name, Error: why})
		}
		return res
	}
	input, _ := execcmd.SelectInput(body)
	o := originFrom(r.ctx)
	res.src = keptvars.Source{
		Kind: keptvars.SourceScript, MCP: "exec", Tool: "exec", Request: request,
		Client: o.Client, TaskID: o.TaskID, SessionID: o.SessionID,
	}
	run, failed := stageKeeps(r.ctx, r.s.cfg.Kept, keptScope(r.ctx), k, input, true)
	res.failed = failed
	if len(run.order) > 0 {
		res.staged = run
		res.mask = run.mask
	}
	return res
}

// stageKeeps runs every keep filter on input and stages each value, secret or plain, until the result is final.
// A filter that fails is reported in failed and stages nothing.
func stageKeeps(ctx context.Context, store KeptStore, scope string, k *execKeep, input any, secret bool) (*keptRun, []keptFailure) {
	run := newKeptRun(store, scope)
	var failed []keptFailure
	for _, name := range k.names {
		v, err := execcmd.RunKeep(ctx, k.codes[name], input)
		if err != nil {
			failed = append(failed, keptFailure{Name: name, Error: err.Error()})
			continue
		}
		run.stage(name, v, secret)
	}
	return run, failed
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
