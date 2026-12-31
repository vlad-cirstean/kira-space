// A Provider implements role interfaces; callers depend on the narrowest role and never name an
// agent.
package harness

import (
	"context"
	"errors"
	"fmt"
	"log/slog"
	"slices"
	"strings"

	"github.com/kirathecat/kira-studio/packages/theme/src/i18n"
)

// DefaultProvider is the provider used when none is configured or the configured one is unknown.
const DefaultProvider = "claude"

// Provider is one agent harness: ID is the agent.provider setting value; Headless is an optional
// role reached through HeadlessOf.
type Provider interface {
	ID() string
	Label() string
	// Command is the agent CLI's name as a user types it ("claude").
	Command() string
	// ProductLabel is the product's full name ("Claude Code").
	ProductLabel() string
	// HeadlessLabel is the command line of a background run as a user reads it ("claude -p").
	HeadlessLabel() string
	ModelLabel(alias string) string
	Models() Catalog
	Locator
	Interactive
	Sandboxed
	MCPHost
}

type Locator interface {
	// Locate resolves the agent CLI as a launch does; an absolute bin is tried alone (test seam); a
	// miss is the not-found ipcerr.
	Locate(ctx context.Context, bin string) (string, error)
	Available() error
}

// Catalog is a provider's model aliases; Default is used when none is chosen.
type Catalog struct {
	Aliases []string
	Default string
	// Efforts are the effort levels the provider's interactive launch takes; empty means it takes
	// none.
	Efforts []string
	// FullIDPrefix marks a full model id the provider resolves itself ("claude-"); "" means only
	// Aliases are valid.
	FullIDPrefix string
}

func (c Catalog) Valid(m string) bool { return slices.Contains(c.Aliases, m) }

// CheckModel refuses a model that is neither an alias nor a full id; "" means the provider default.
func (c Catalog) CheckModel(m string) error {
	if m == "" || c.Valid(m) || (c.FullIDPrefix != "" && strings.HasPrefix(m, c.FullIDPrefix)) {
		return nil
	}
	return fmt.Errorf("unknown model %q; valid: %s", m, strings.Join(c.Aliases, ", "))
}

// CheckEffort refuses an effort the provider does not take; "" means the provider default.
func (c Catalog) CheckEffort(e string) error {
	if e == "" || slices.Contains(c.Efforts, e) {
		return nil
	}
	if len(c.Efforts) == 0 {
		return fmt.Errorf("effort %q refused: this provider takes no effort level on an interactive launch", e)
	}
	return fmt.Errorf("unknown effort %q; valid: %s", e, strings.Join(c.Efforts, ", "))
}

// ModelLister is a provider whose model ids depend on the user's logins and are listed by its CLI.
type ModelLister interface {
	ListModels(ctx context.Context, bin string) ([]string, error)
}

// CheckLaunch checks model and effort against what p offers. checked is false when the provider
// lists its models and the list was unavailable, so the model was accepted as given.
func CheckLaunch(ctx context.Context, p Provider, bin, model, effort string) (checked bool, err error) {
	c := p.Models()
	if err := c.CheckEffort(effort); err != nil {
		return false, err
	}
	if model == "" || c.Valid(model) {
		return true, nil
	}
	if l, ok := p.(ModelLister); ok {
		ids, lerr := l.ListModels(ctx, bin)
		if lerr != nil || len(ids) == 0 {
			slog.Warn("agent: model list unavailable", "scope", "harness", "provider", p.ID(), "err", lerr)
			return false, nil
		}
		if slices.Contains(ids, model) {
			return true, nil
		}
		return true, fmt.Errorf("unknown model %q; valid: %s", model, strings.Join(append(slices.Clone(c.Aliases), ids...), ", "))
	}
	return true, c.CheckModel(model)
}

type Registry struct {
	byID map[string]Provider
	ids  []string
}

// NewRegistry registers ps in order; a duplicate ID panics, a programming error.
func NewRegistry(ps ...Provider) *Registry {
	r := &Registry{byID: map[string]Provider{}}
	for _, p := range ps {
		id := p.ID()
		if _, dup := r.byID[id]; dup {
			panic("harness: duplicate provider " + id)
		}
		r.byID[id] = p
		r.ids = append(r.ids, id)
	}
	return r
}

func (r *Registry) Get(id string) (Provider, bool) {
	p, ok := r.byID[id]
	return p, ok
}

func (r *Registry) IDs() []string { return slices.Clone(r.ids) }

// Models is every registered catalog in registration order, deduplicated, with the default
// provider's default (else the first provider's).
func (r *Registry) Models() Catalog {
	var out Catalog
	for _, id := range r.ids {
		c := r.byID[id].Models()
		for _, a := range c.Aliases {
			if !slices.Contains(out.Aliases, a) {
				out.Aliases = append(out.Aliases, a)
			}
		}
		if out.Default == "" || id == DefaultProvider {
			out.Default = c.Default
		}
	}
	return out
}

// Selector resolves the active provider per call, so a settings change applies to the next call.
type Selector struct {
	Registry *Registry
	// ID reads agent.provider; nil means DefaultProvider.
	ID func() (string, error)
}

// Active falls back to DefaultProvider, with a warning, on a read error, "" or an unknown id.
func (s Selector) Active() Provider {
	id := DefaultProvider
	if s.ID != nil {
		got, err := s.ID()
		switch {
		case err != nil:
			slog.Warn("agent: read provider, using default", "scope", "harness", "err", err)
		case got != "":
			id = got
		}
	}
	if p, ok := s.Registry.Get(id); ok {
		return p
	}
	slog.Warn("agent: unknown provider, using default", "scope", "harness", "provider", id)
	p, ok := s.Registry.Get(DefaultProvider)
	if !ok {
		panic("harness: default provider " + DefaultProvider + " is not registered")
	}
	return p
}

// ErrProviderGone: the provider a stored conversation ran under is not registered any more.
var ErrProviderGone = errors.New("harness: provider gone")

// For resolves the provider a stored conversation ran under; "" means DefaultProvider, the id rows
// from before providers carry.
func (s Selector) For(id string) (Provider, error) {
	if id == "" {
		id = DefaultProvider
	}
	if p, ok := s.Registry.Get(id); ok {
		return p, nil
	}
	return nil, fmt.Errorf("%w: %s", ErrProviderGone, id)
}

// Failure kinds a provider reports; match with errors.Is.
var (
	ErrNotFound    = errors.New("harness: not found")
	ErrUnsupported = errors.New("harness: unsupported")
)

// MissingRole is the refusal for a role the provider does not implement.
type MissingRole struct{ Agent, Role string }

func (e *MissingRole) Error() string {
	return i18n.T("backend.core.agent.missingRole.body", map[string]string{"agent": e.Agent, "role": e.Role})
}

func HeadlessOf(p Provider) (Headless, bool) {
	h, ok := p.(Headless)
	return h, ok
}

// CostCapper is a provider that may lack a cost cap; one without it caps cost.
type CostCapper interface {
	CapsCost() bool
}

// CapsCost reports whether p can enforce HeadlessSpec.MaxBudgetUSD.
func CapsCost(p Provider) bool {
	c, ok := p.(CostCapper)
	return !ok || c.CapsCost()
}

// PromptEchoer is a provider whose prompt event carries the submitted prompt, so a delivery ref in
// it proves the agent took the paste.
type PromptEchoer interface {
	EchoesPrompt() bool
}

// EchoesPrompt reports whether p's prompt events carry the prompt.
func EchoesPrompt(p Provider) bool {
	e, ok := p.(PromptEchoer)
	return ok && e.EchoesPrompt()
}

// Error is a provider's user-facing error: Msg is shown, Kind matches errors.Is.
type Error struct {
	Kind error
	Msg  string
}

func (e *Error) Error() string { return e.Msg }

func (e *Error) Unwrap() error { return e.Kind }
