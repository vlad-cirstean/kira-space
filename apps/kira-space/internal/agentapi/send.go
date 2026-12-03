package agentapi

import (
	"cmp"
	"context"
	"errors"
	"fmt"
	"log/slog"
	"net/url"
	"sort"
	"strings"
	"unicode/utf8"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapterhost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/apifiles"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/apivars"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/httpclient"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/keptvars"
	"github.com/kirathecat/kira-studio/internal/secrets"
)

const (
	httpclientMaxMb  = 5
	httpclientMaxHop = 10
)

var ErrPlanChanged = errors.New("environment changed while waiting for approval; send again")

// Send re-plans against the current policy, so a removed host blocks it, then sends; a non-nil
// approved must still plan the same.
func (s *Service) Send(ctx context.Context, in Input, approved *Planned) (Result, error) {
	p, err := s.plan(in, true)
	if err != nil {
		return Result{}, err
	}
	if p.MissingInputs() > 0 {
		return Result{}, errInputMissing
	}
	if approved != nil && !p.sameRequest(*approved) {
		return Result{}, ErrPlanChanged
	}
	if approved != nil {
		if err := p.checkKeptCurrent(*approved); err != nil {
			return Result{}, err
		}
	}
	// An allow rule removed since the plan would turn an unprompted send into a prompted one.
	if approved != nil && approved.AllowedByRule && !p.AllowedByRule {
		return Result{}, ErrPlanChanged
	}
	g, err := s.Globals()
	if err != nil {
		slog.Warn("agent api: read settings", "scope", "agentapi", "err", err)
		return Result{}, errors.New("the API settings could not be read")
	}
	opened, err := s.Secrets.OpenAll()
	if err != nil {
		slog.Warn("agent api: open secrets", "scope", "agentapi", "err", err)
		return Result{}, errors.New("the saved secrets could not be read")
	}
	req, used, err := buildRequest(p, opened)
	if err != nil {
		return Result{}, err
	}
	m := newMask(opened, used, s.keptSecrets(), p.secretKeptTexts())
	return s.run(ctx, p, req, optionsFor(p, g, m), m, in.Recorded)
}

// buildRequest resolves the secrets into the request; only this function holds plaintext.
func buildRequest(p Planned, opened *apifiles.Opened) (httpclient.Request, []apivars.UsedSecret, error) {
	refs := make(map[string]string, len(p.creds))
	for _, c := range p.creds {
		refs[c.name] = c.secretName
	}
	r := apivars.NewResolverFor(refs, opened.Source())
	kr := p.keptResolver()
	var keptErr error
	field := func(text string, mode insertMode, lit func(string) string) string {
		out, err := kr.text(text, mode, lit)
		if err != nil && keptErr == nil {
			keptErr = err
		}
		return out
	}
	target := field(p.base, insertURL, r.URLText)
	extra := make([]NameValue, len(p.extra))
	for i, e := range p.extra {
		extra[i] = NameValue{Name: field(e.Name, insertScalar, r.Text), Value: field(e.Value, insertScalar, r.Text)}
	}
	req := httpclient.Request{Method: p.Method, URL: withQuery(target, extra, false)}
	for _, h := range p.Headers {
		req.Headers = append(req.Headers, httpclient.Header{Name: field(h.Name, insertScalar, r.Text), Value: field(h.Value, insertScalar, r.Text)})
	}
	if p.ContentType != "" {
		req.Headers = append(req.Headers, httpclient.Header{Name: "Content-Type", Value: field(p.ContentType, insertScalar, r.Text)})
	}
	switch {
	case p.Body != "":
		mode := insertRaw
		if isJSONType(requestContentType(p.ContentType, p.Headers)) {
			mode = insertJSON
		}
		req.Body = httpclient.Body{Mode: string(httpclient.BodyRaw), Raw: field(p.Body, mode, r.Text)}
	case len(p.Form) > 0:
		fields := make([]httpclient.Field, len(p.Form))
		for i, f := range p.Form {
			fields[i] = httpclient.Field{Name: field(f.Name, insertScalar, r.Text), Value: field(f.Value, insertScalar, r.Text)}
		}
		req.Body = httpclient.Body{Mode: string(httpclient.BodyURLEncoded), URLEncoded: fields}
	}
	if keptErr == nil && kr != nil {
		keptErr = checkFinal(req)
	}
	if keptErr != nil {
		return req, nil, keptErr
	}
	if err := r.Err(); err != nil {
		return req, nil, err
	}
	if err := sameTarget(p, req.URL); err != nil {
		return req, nil, err
	}
	return req, r.Used(), nil
}

func sameTarget(p Planned, final string) error {
	u, err := url.Parse(final)
	if err != nil || u.Hostname() != p.Host {
		return errors.New("the request target changed while resolving credentials")
	}
	return nil
}

func optionsFor(p Planned, g Globals, m mask) httpclient.Options {
	timeoutMs := p.TimeoutSeconds * 1000
	maxMb := min(max(g.MaxResponseMb, 1), httpclientMaxMb)
	maxHops := min(max(g.MaxRedirects, 0), httpclientMaxHop)
	verify := true
	follow := p.FollowRedirects
	origin, _ := url.Parse(p.URL) // nil on a parse failure: no same-host allowance
	userOrigin := ""
	if p.UsesUserValue() {
		userOrigin = p.Origin
	}
	opts := httpclient.Options{
		RequestTimeoutMs: &timeoutMs, MaxResponseMb: &maxMb, SSLVerify: &verify,
		FollowRedirects: &follow, MaxRedirects: &maxHops, Ephemeral: true,
		WireMask: m.repl, RedirectGuard: redirectGuard(p.Method, p.creds, p.access, origin, !p.AllowedByRule, userOrigin),
	}
	if g.HTTPVersion != "" {
		opts.HTTPVersion = &g.HTTPVersion
	}
	return opts
}

// run sends the request under its own http op row unless recorded: a recorded caller (exec curl)
// holds the row and Stop.
func (s *Service) run(ctx context.Context, p Planned, req httpclient.Request, opts httpclient.Options, m mask, recorded bool) (Result, error) {
	var resp httpclient.Response
	if recorded {
		var err error
		if resp, err = httpclient.Send(ctx, req, opts); err != nil {
			return Result{}, errors.New(m.text(err.Error()))
		}
	} else {
		_, value, err := s.Ops.RunOp(ctx, adapterhost.OpSpec{Kind: "http"}, func(runCtx context.Context, op *adapters.OpCtx) (any, error) {
			op.SetCommand(m.text(p.Method + " " + p.URL))
			resp, err := httpclient.Send(runCtx, req, opts)
			if err != nil {
				return nil, errors.New(m.text(err.Error()))
			}
			op.SetCommand(m.text(fmt.Sprintf("%s %s → %d %s", p.Method, p.URL, resp.Status, resp.StatusText)))
			return resp, nil
		})
		if err != nil {
			return Result{}, errors.New(m.text(err.Error()))
		}
		resp, _ = value.(httpclient.Response)
	}
	res := maskResult(resp, m, cmp.Or(p.bodyCap, p.MaxResponseBytes), p.tailCap)
	res.Mask = m.text
	return res, nil
}

// mask turns the rendered forms of used secrets into their {{name}}, then any plaintext of any Api
// secret into the mask.
type mask struct {
	repl   *strings.Replacer
	all    *secrets.Masker
	maxLen int
}

// keptSecrets is every live secret kept value of every scope: a response may echo a value another
// session supplied.
func (s *Service) keptSecrets() []keptvars.Entry {
	if s.Kept == nil {
		return nil
	}
	return s.Kept.Secrets()
}

// newMask builds the request's masker over Api secrets, secret kept entries and extra texts; one
// replacer, longest first, so the wire capture masks too.
func newMask(opened *apifiles.Opened, used []apivars.UsedSecret, kept []keptvars.Entry, extra []string) mask {
	values := append(append(opened.Values(), keptvars.SecretRaw(kept)...), extra...)
	m := mask{repl: mergedReplacer(apivars.ReplacerPairs(used), secretSpellings(used), keptvars.SecretPairs(kept)), all: secrets.NewMasker(values...)}
	for _, v := range values {
		m.maxLen = max(m.maxLen, len(v))
	}
	return m
}

// secretSpellings maps every echoable spelling of a used API secret to its placeholder (apivars
// covers only query and path escapes).
func secretSpellings(used []apivars.UsedSecret) []string {
	var out []string
	for _, u := range used {
		if u.Rendered == "" {
			continue
		}
		for _, f := range keptvars.Spellings(u.Rendered) {
			out = append(out, f, u.Placeholder)
		}
	}
	return out
}

func mergedReplacer(lists ...[]string) *strings.Replacer {
	type pair struct{ old, new string }
	var ps []pair
	for _, l := range lists {
		for i := 0; i+1 < len(l); i += 2 {
			ps = append(ps, pair{l[i], l[i+1]})
		}
	}
	if len(ps) == 0 {
		return nil
	}
	sort.SliceStable(ps, func(i, j int) bool { return len(ps[i].old) > len(ps[j].old) })
	args := make([]string, 0, 2*len(ps))
	for _, p := range ps {
		args = append(args, p.old, p.new)
	}
	return strings.NewReplacer(args...)
}

func (m mask) text(s string) string {
	if m.repl != nil {
		s = m.repl.Replace(s)
	}
	return m.all.Mask(s)
}

func maskResult(resp httpclient.Response, m mask, capBytes int, tail bool) Result {
	r := Result{
		Status: resp.Status, StatusText: m.text(resp.StatusText), BodyBytes: resp.BodyBytes, ElapsedMs: resp.ElapsedMs,
		FinalURL: m.text(resp.FinalURL), Headers: []NameValue{}, Redirects: []Redirect{},
	}
	for _, h := range resp.Headers {
		r.Headers = append(r.Headers, NameValue{Name: h.Name, Value: m.text(h.Value)})
		if strings.EqualFold(h.Name, "Content-Type") {
			r.ContentType = m.text(h.Value)
		}
	}
	for _, hop := range resp.Redirects {
		r.Redirects = append(r.Redirects, Redirect{Status: hop.Status, URL: m.text(hop.URL)})
	}
	if resp.BodyEncoding == "base64" {
		r.Binary, r.Truncated = true, resp.BodyTruncated
		return r
	}
	body := resp.Body
	if resp.BodyTruncated {
		// A secret cut by the client's own cap would leave a prefix the masker cannot match.
		body = body[:max(len(body)-6*m.maxLen, 0)]
	}
	if tail {
		r.Body, r.Truncated = TailLines(m.text(body), capBytes)
	} else {
		r.Body, r.Truncated = capText(m.text(body), capBytes)
	}
	r.Truncated = r.Truncated || resp.BodyTruncated
	return r
}

func capText(s string, n int) (string, bool) {
	if len(s) <= n {
		return s, false
	}
	for n > 0 && !utf8.RuneStart(s[n]) {
		n--
	}
	return s[:n], true
}
