// Package agentapi plans and sends agent API requests under policy: only user-available variables,
// secrets only toward allowed hosts, TLS always verified, responses masked.
package agentapi

import (
	"context"
	"slices"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapterhost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/apifiles"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execrules"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/keptvars"
)

// NameValue is one header, query or form entry.
type NameValue struct {
	Name  string `json:"name"`
	Value string `json:"value"`
}

// Input is an agent request as sent; may hold {{name}} references.
type Input struct {
	EnvironmentID string
	Method        string
	URL           string
	Headers       []NameValue
	Query         []NameValue
	Body          string
	ContentType   string
	Form          []NameValue
	// TimeoutSeconds, MaxResponseBytes and FollowRedirects take defaults when zero or nil.
	TimeoutSeconds   int
	MaxResponseBytes int
	FollowRedirects  *bool
	// Scope is the caller's kept-variable scope; empty means none.
	Scope string
	// ScriptBodyBytes caps the masked body a transform script reads; 0 means MaxResponseBytes.
	ScriptBodyBytes int
	// TailCap keeps the last whole lines, for select filters.
	TailCap bool
	// Inputs are values the agent asks the user for, each used as {{secret.<name>}}.
	Inputs []InputDecl
	// Staged are values a prepare script saved; ids start with "staged:".
	Staged map[string]keptvars.Entry
	// Recorded: the caller records the send under its own op row, ctx and Stop; Send skips the http
	// row.
	Recorded bool
}

// MaxScriptBodyBytes bounds ScriptBodyBytes.
const MaxScriptBodyBytes = 2 << 20

// Credential is a secret and the hosts it may go to; never a value.
type Credential struct {
	Name  string   `json:"name"`
	Hosts []string `json:"hosts"`
}

// VarUse is a variable the request references; a secret's value is always "".
type VarUse struct {
	Name   string `json:"name"`
	Value  string `json:"value"`
	Secret bool   `json:"secret"`
}

// EnvInfo names the environment a request runs in.
type EnvInfo struct {
	ID    string
	Name  string
	Color string
	// AutoApproveReads is the environment's agentAutoApproveReads.
	AutoApproveReads bool
	// Review is inherit, review or send per class; "" means inherit.
	Review ReviewSetting
}

type ReviewSetting struct {
	Read, Write string
}

// Planned is a policy-checked request, not yet sent; holds {{name}} references, no secret values.
type Planned struct {
	access      execrules.HTTPPolicy
	Env         EnvInfo
	Method      string
	URL         string
	Host        string
	Query       []NameValue
	Headers     []NameValue
	Body        string
	ContentType string
	Form        []NameValue
	Variables   []VarUse
	Credentials []Credential
	// Kept lists kept variables the request uses.
	Kept []KeptUse
	// Inputs list declared inputs and stored-value state; Origin (scheme://host[:port]) keys user
	// values.
	Inputs []InputUse
	Origin string

	// AllowedByRule means an allow rule matched.
	AllowedByRule bool
	// AskByRule means an ask rule matched.
	AskByRule bool

	FollowRedirects  bool
	TimeoutSeconds   int
	MaxResponseBytes int

	// bodyCap is the masked body cap; 0 means MaxResponseBytes.
	bodyCap int
	// tailCap makes bodyCap cut from the end.
	tailCap bool

	// base is the URL template before query entries.
	base  string
	extra []NameValue
	creds []credential
	// keptValues holds kept values for one send; set by Send's plan.
	keptValues map[string]keptValue
}

func (p Planned) sameRequest(o Planned) bool {
	return p.Method == o.Method && p.URL == o.URL && p.Body == o.Body && p.ContentType == o.ContentType &&
		slices.Equal(p.Headers, o.Headers) && slices.Equal(p.Query, o.Query) && slices.Equal(p.Form, o.Form)
}

// HasBody reports whether the request sends a body.
func (p Planned) HasBody() bool { return p.Body != "" || len(p.Form) > 0 }

// Redirect is one followed hop.
type Redirect struct {
	Status int    `json:"status"`
	URL    string `json:"url"`
}

// Result is a masked, capped response; Body is empty if binary.
type Result struct {
	Status      int         `json:"status"`
	StatusText  string      `json:"statusText"`
	Headers     []NameValue `json:"headers"`
	ContentType string      `json:"contentType"`
	Body        string      `json:"body,omitempty"`
	Binary      bool        `json:"binary,omitempty"`
	BodyBytes   int         `json:"bodyBytes"`
	Truncated   bool        `json:"truncated"`
	// Hint names the next step when Truncated.
	Hint      string     `json:"hint,omitempty"`
	ElapsedMs int        `json:"elapsedMs"`
	FinalURL  string     `json:"finalUrl"`
	Redirects []Redirect `json:"redirects"`
	// Inputs says what happened to each declared input.
	Inputs []InputStatus `json:"inputs,omitempty"`

	// Mask removes secrets from text derived from the response; nil on a zero Result.
	Mask func(string) string `json:"-"`
}

// InputStatus is what became of a declared input: supplied, reused or replaced.
type InputStatus struct {
	Name             string `json:"name"`
	Status           string `json:"status"`
	ExpiresInSeconds int    `json:"expiresInSeconds"`
}

// VarView is an available variable as listed; never a value.
type VarView struct {
	Name   string   `json:"name"`
	Secret bool     `json:"secret"`
	Hosts  []string `json:"hosts,omitempty"`
}

// EnvView is an environment with at least one agent-available variable.
type EnvView struct {
	ID               string    `json:"id"`
	Name             string    `json:"name"`
	Description      string    `json:"description"`
	Color            string    `json:"color"`
	AutoApproveReads bool      `json:"autoApproveReads"`
	Variables        []VarView `json:"variables"`
	// Review stays off the wire of ApiConfigService.AgentAccess; dbmcp resolves it for agents.
	Review ReviewSetting `json:"-"`
}

// Globals are the user's API settings requests inherit.
type Globals struct {
	HTTPVersion   string
	MaxResponseMb int
	MaxRedirects  int
}

// EnvSource reads environment files (apifiles.Store satisfies it).
type EnvSource interface {
	EnvironmentList() ([]apifiles.EnvironmentRef, error)
	EnvironmentByID(id string) (apifiles.EnvironmentRef, error)
}

// SecretOpener decrypts the Api secrets (apifiles.Secrets satisfies it).
type SecretOpener interface {
	OpenAll() (*apifiles.Opened, error)
}

// OpRunner runs a logged operation (adapterhost.Host satisfies it).
type OpRunner interface {
	RunOp(ctx context.Context, spec adapterhost.OpSpec, fn func(context.Context, *adapters.OpCtx) (any, error)) (string, any, error)
}

// Service plans and sends agent requests.
type Service struct {
	Envs    EnvSource
	Secrets SecretOpener
	Ops     OpRunner
	// Globals is read fresh per send.
	Globals func() (Globals, error)
	// Access is the user's API access rules; nil means none.
	Access func() (execrules.HTTPPolicy, error)
	// Kept resolves {{plain.<name>}} and {{secret.<name>}} references; nil refuses them all.
	Kept KeptReader
}
