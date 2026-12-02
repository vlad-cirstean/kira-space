package execcmd

import (
	"encoding/json"
	"net/url"
	"regexp"
	"strconv"
	"strings"
)

var reDigits = regexp.MustCompile(`^[0-9]{1,9}$`)

var reHeader = regexp.MustCompile(`^[A-Za-z0-9!#$%&'*+.^_|~-]+:[^\r\n]*$`)

var curlRenderer = Renderer{
	Binary: "curl",
	Flags: []Flag{
		{Long: "request", Short: "X", Meta: "METHOD", Enum: HTTPMethods},
		{Long: "url", Meta: "URL", Hide: true, Role: RoleTarget},
		{Long: "header", Short: "H", Meta: "'Name: value'", Pattern: reHeader, Repeat: true, Shape: ShapeHeader},
		{Long: "json", Meta: "JSON", Shape: ShapeBody},
		{Long: "data", Short: "d", Meta: "JSON", Shape: ShapeBody},
		{Long: "data-raw", Meta: "JSON", Hide: true, Shape: ShapeBody},
		{Long: "location", Short: "L"},
		{Long: "max-time", Meta: "SECONDS", Pattern: reDigits},
		{Long: "max-filesize", Meta: "BYTES", Pattern: reDigits, Role: RoleOutput},
		{Long: "data-urlencode", Meta: "name=value", Repeat: true, Shape: ShapeKV},
		{Long: "form", Short: "F", Meta: "name=value", Repeat: true, Shape: ShapeKV},
		{Long: "silent", Short: "s", Hide: true, Role: RoleOutput},
		{Long: "show-error", Short: "S", Hide: true, Role: RoleOutput},
		{Long: "fail", Short: "f", Hide: true, Role: RoleOutput},
	},
	Notes: curlNotes,
	Note:  "URL http(s), body JSON unless a non-JSON Content-Type header is given, or form fields, secrets as {{secret.NAME}}. Redirects are not followed without -L",
}

// HTTPMethods are the methods exec curl accepts and curl rules name.
var HTTPMethods = []string{"GET", "HEAD", "OPTIONS", "POST", "PUT", "PATCH", "DELETE"}

func init() {
	curlRenderer.Render = renderCurl
	Register(Entry{
		Renderer:    curlRenderer,
		Label:       "curl",
		Builtin:     true,
		Target:      TargetHost,
		TargetLabel: "host",
		Verbs:       HTTPMethods,
		Defaults:    Levels{Read: Ask, Write: Ask, Destructive: Ask},
	})
}

// MethodEffect is the effect of one HTTP method.
func MethodEffect(method string) Effect {
	switch method {
	case "GET", "HEAD", "OPTIONS":
		return Read
	case "DELETE":
		return Destructive
	}
	return Write
}

func renderCurl(argv []string, _ RenderCtx) (Result, error) {
	r := curlRenderer
	p, err := r.parseFlags(argv[1:])
	if err != nil {
		return Result{}, err
	}
	rawURL, hasURL := p.Get("url")
	switch {
	case hasURL && len(p.Pos) == 0:
	case !hasURL && len(p.Pos) == 1:
		rawURL = p.Pos[0]
	default:
		return Result{}, r.deny("give exactly one URL")
	}
	host, err := checkURL(r, rawURL)
	if err != nil {
		return Result{}, err
	}
	body, form, bodies, err := curlPayload(r, p)
	if err != nil {
		return Result{}, err
	}
	method, ok := p.Get("request")
	if !ok {
		method = "GET"
		if bodies == 1 || len(form) > 0 {
			method = "POST"
		}
	}
	req := &CurlReq{Method: method, URL: rawURL, Body: body, Form: form, Follow: p.Has("location")}
	if v, ok := p.Get("max-time"); ok {
		req.TimeoutSeconds, _ = strconv.Atoi(v)
	}
	if v, ok := p.Get("max-filesize"); ok {
		req.MaxResponseBytes, _ = strconv.Atoi(v)
	}
	var names []string
	for _, h := range p.All("header") {
		n, v, _ := strings.Cut(h, ":")
		req.Headers = append(req.Headers, Header{Name: n, Value: strings.TrimSpace(v)})
		names = append(names, n)
	}
	res := Result{
		Binary: "curl", Verb: method, Effect: MethodEffect(method), Argv: argv, Host: host, Curl: req, Alone: true,
		Summary: method + " " + host,
		Details: curlDetails(method, host, req.Follow, len(form), names),
	}
	return res, nil
}

// curlPayload reads the body flags and form fields: the body text, the form, and how many body flags came.
func curlPayload(r Renderer, p Parsed) (body string, form []Header, bodies int, err error) {
	for _, name := range []string{"data-urlencode", "form"} {
		for _, v := range p.All(name) {
			n, val, ok := strings.Cut(v, "=")
			if !ok || n == "" {
				return "", nil, 0, r.deny("--%s takes name=value", name)
			}
			if strings.HasPrefix(val, "@") {
				return "", nil, 0, r.deny("--%s file uploads are not supported", name)
			}
			form = append(form, Header{Name: n, Value: val})
		}
	}
	for _, name := range []string{"json", "data", "data-raw"} {
		if v, ok := p.Get(name); ok {
			bodies++
			body = v
		}
	}
	switch {
	case bodies > 1:
		return "", nil, 0, r.deny("give one body flag")
	case bodies > 0 && len(form) > 0:
		return "", nil, 0, r.deny("give a body or form fields, not both")
	case bodies == 1 && jsonBodyRequired(p.All("header")) && !json.Valid([]byte(refSlot.ReplaceAllString(body, "null"))):
		return "", nil, 0, r.deny("body must be valid JSON")
	}
	return body, form, bodies, nil
}

// curlDetails lists the facts the card shows for a curl request.
func curlDetails(method, host string, follow bool, formFields int, headerNames []string) []Detail {
	d := []Detail{{"Method", method}, {"Host", host}}
	if follow {
		d = append(d, Detail{"Redirects", "followed"})
	}
	if formFields > 0 {
		d = append(d, Detail{"Form fields", strconv.Itoa(formFields)})
	}
	if len(headerNames) > 0 {
		d = append(d, Detail{"Headers", strings.Join(headerNames, ", ")})
	}
	return d
}

// refSlot is a {{variable}} reference. A bare one stands for any JSON value, so the body is checked with
// each reference read as null; the reference itself is checked when the request plans.
var refSlot = regexp.MustCompile(`\{\{[^{}]*\}\}`)

// jsonBodyRequired: a body must be JSON unless a Content-Type header names another type.
func jsonBodyRequired(headers []string) bool {
	for _, h := range headers {
		if n, v, _ := strings.Cut(h, ":"); strings.EqualFold(n, "content-type") && !strings.Contains(strings.ToLower(v), "json") {
			return false
		}
	}
	return true
}

// checkURL accepts an absolute http(s) URL, or one that starts with a {{name}} variable.
func checkURL(r Renderer, raw string) (string, error) {
	if strings.HasPrefix(raw, "{{") {
		end := strings.Index(raw, "}}")
		if end < 0 {
			return "", r.deny("unterminated {{variable}} in URL")
		}
		return raw[:end+2], nil
	}
	u, err := url.Parse(raw)
	if err != nil || (u.Scheme != "http" && u.Scheme != "https") || u.Host == "" {
		return "", r.deny("URL must be absolute http or https")
	}
	return u.Host, nil
}
