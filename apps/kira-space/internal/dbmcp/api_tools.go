package dbmcp

import (
	"context"
	"slices"
	"strings"
	"unicode/utf16"
	"unicode/utf8"

	"github.com/google/jsonschema-go/jsonschema"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/agentapi"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/apivars"
	"github.com/kirathecat/kira-studio/internal/approvals"
)

// APIRequester is dbmcp's consumer-declared view of the agent API service: *agentapi.Service.
type APIRequester interface {
	// Environments lists the environments that share variables with agents; never a value.
	Environments() ([]agentapi.EnvView, error)
	// Plan checks a request against the policy without sending it.
	Plan(in agentapi.Input) (agentapi.Planned, error)
	// Send re-plans and sends the request, refusing when approved (the plan the user saw) no longer
	// matches; the result is masked and capped.
	Send(ctx context.Context, in agentapi.Input, approved *agentapi.Planned) (agentapi.Result, error)
}

type apiPair struct {
	Name  string `json:"name"`
	Value string `json:"value"`
}

func pairs(in []apiPair) []agentapi.NameValue {
	out := make([]agentapi.NameValue, len(in))
	for i, p := range in {
		out[i] = agentapi.NameValue(p)
	}
	return out
}

func isReadMethod(m string) bool { return m == "GET" || m == "HEAD" || m == "OPTIONS" }

// pinScriptObject pins script to an object (the generated schema is a nullable object) and returns it.
func pinScriptObject(sch *jsonschema.Schema) *jsonschema.Schema {
	script := sch.Properties["script"]
	script.Type, script.Types = "object", nil
	return script
}

// fixScriptSchema pins script to an object and makes script.input any JSON: the generated schemas are a
// nullable object and a byte array.
func fixScriptSchema(sch *jsonschema.Schema) {
	script := pinScriptObject(sch)
	input := script.Properties["input"]
	script.Properties["input"] = &jsonschema.Schema{Description: input.Description}
}

// --- approval item ---

const apiBodyDisplayBytes = 64 << 10

type apiEnvPayload struct {
	ID    string `json:"id"`
	Name  string `json:"name"`
	Color string `json:"color"`
}

type apiHeaderPayload struct {
	Name   string `json:"name"`
	Value  string `json:"value"`
	Masked bool   `json:"masked"`
}

type apiAuthPayload struct {
	Scheme  string `json:"scheme"`
	Display string `json:"display"`
}

type apiBodyPayload struct {
	ContentType string    `json:"contentType"`
	Text        string    `json:"text"`
	Truncated   bool      `json:"truncated"`
	Form        []apiPair `json:"form"`
}

type apiPayload struct {
	Method          string                `json:"method"`
	URL             string                `json:"url"`
	Host            string                `json:"host"`
	Environment     *apiEnvPayload        `json:"environment"`
	Query           []apiPair             `json:"query"`
	Headers         []apiHeaderPayload    `json:"headers"`
	Auth            *apiAuthPayload       `json:"auth"`
	Body            *apiBodyPayload       `json:"body"`
	Variables       []agentapi.VarUse     `json:"variables"`
	Credentials     []agentapi.Credential `json:"credentials"`
	FollowRedirects bool                  `json:"followRedirects"`
	TimeoutSeconds  int                   `json:"timeoutSeconds"`
	Kept            []agentapi.KeptUse    `json:"kept,omitempty"`
	// Inputs are the values the card asks the user to type, or reuses; never a value.
	Inputs []apiInputPayload `json:"inputs"`
	// ReviewOffered shows "review the response"; ReviewResult says the settings already hold it.
	ReviewOffered bool `json:"reviewOffered"`
	ReviewResult  bool `json:"reviewResult"`
}

// maskedNames lists the plan's secret variable names, sorted and unique.
func maskedNames(p *agentapi.Planned) []string {
	out := make([]string, 0, len(p.Credentials))
	for _, c := range p.Credentials {
		out = append(out, c.Name)
	}
	slices.Sort(out)
	return slices.Compact(out)
}

// apiTargetOp is the host, environment and method an API item shows in its header.
func apiTargetOp(p *agentapi.Planned) (approvals.Target, approvals.Operation) {
	if p == nil {
		p = &agentapi.Planned{}
	}
	location := "No environment"
	color := "none"
	if p.Env.ID != "" {
		location, color = p.Env.Name, p.Env.Color
	}
	target := approvals.Target{Name: p.Host, Kind: "http", Color: color, Location: location}
	return target, approvals.Operation{Class: "request", Tone: methodTone(p.Method)}
}

func methodTone(m string) string {
	switch m {
	case "GET", "HEAD", "OPTIONS":
		return "neutral"
	case "DELETE":
		return "danger"
	}
	return "caution"
}

func apiPayloadOf(p *agentapi.Planned) apiPayload {
	out := apiPayload{
		Method: p.Method, URL: p.URL, Host: p.Host, Query: nonNilPairs(pairsOf(p.Query)),
		Headers: apiHeaders(p), Variables: nonNilVars(p.Variables), Credentials: nonNilCreds(p.Credentials),
		FollowRedirects: p.FollowRedirects, TimeoutSeconds: p.TimeoutSeconds,
	}
	if p.Env.ID != "" {
		out.Environment = &apiEnvPayload{ID: p.Env.ID, Name: p.Env.Name, Color: p.Env.Color}
	}
	for _, h := range out.Headers {
		if strings.EqualFold(h.Name, "Authorization") {
			scheme, _, _ := strings.Cut(strings.TrimSpace(h.Value), " ")
			out.Auth = &apiAuthPayload{Scheme: scheme, Display: h.Value}
		}
	}
	out.Body = apiBody(p)
	out.Kept = displayedKept(p.Kept, out.Body)
	return out
}

func pairsOf(in []agentapi.NameValue) []apiPair {
	out := make([]apiPair, len(in))
	for i, p := range in {
		out[i] = apiPair(p)
	}
	return out
}

func nonNilPairs(in []apiPair) []apiPair {
	if in == nil {
		return []apiPair{}
	}
	return in
}

func nonNilVars(in []agentapi.VarUse) []agentapi.VarUse {
	if in == nil {
		return []agentapi.VarUse{}
	}
	return in
}

func nonNilCreds(in []agentapi.Credential) []agentapi.Credential {
	if in == nil {
		return []agentapi.Credential{}
	}
	return in
}

// apiHeaders marks a header whose value references a credential.
func apiHeaders(p *agentapi.Planned) []apiHeaderPayload {
	secret := map[string]bool{}
	for _, c := range p.Credentials {
		secret[c.Name] = true
	}
	out := make([]apiHeaderPayload, len(p.Headers))
	for i, h := range p.Headers {
		masked := false
		for _, n := range apivars.Names(h.Value) {
			masked = masked || secret[n]
		}
		out[i] = apiHeaderPayload{Name: h.Name, Value: h.Value, Masked: masked}
	}
	return out
}

func apiBody(p *agentapi.Planned) *apiBodyPayload {
	switch {
	case p.Body != "":
		text, cut := capUTF8(p.Body, apiBodyDisplayBytes)
		return &apiBodyPayload{ContentType: bodyContentType(p), Text: text, Truncated: cut}
	case len(p.Form) > 0:
		return &apiBodyPayload{ContentType: "application/x-www-form-urlencoded", Form: pairsOf(p.Form)}
	}
	return nil
}

// bodyContentType is the contentType argument, or the Content-Type header the agent set.
func bodyContentType(p *agentapi.Planned) string {
	if p.ContentType != "" {
		return p.ContentType
	}
	for _, h := range p.Headers {
		if strings.EqualFold(h.Name, "Content-Type") {
			return h.Value
		}
	}
	return ""
}

func capUTF8(s string, n int) (string, bool) {
	if len(s) <= n {
		return s, false
	}
	for n > 0 && !utf8.RuneStart(s[n]) {
		n--
	}
	return s[:n], true
}

// displayedKept drops the body sites the capped body text no longer holds.
func displayedKept(uses []agentapi.KeptUse, body *apiBodyPayload) []agentapi.KeptUse {
	out := make([]agentapi.KeptUse, len(uses))
	shown := 0
	if body != nil {
		shown = len(utf16.Encode([]rune(body.Text)))
	}
	for i, u := range uses {
		u.Sites = slices.DeleteFunc(slices.Clone(u.Sites), func(st agentapi.KeptSite) bool { return st.Field == "body" && st.To > shown })
		out[i] = u
	}
	return out
}

// apiMaxResponseBytes mirrors agentapi's response cap, for the schema text and the cut hint.
const apiMaxResponseBytes = 512 << 10
