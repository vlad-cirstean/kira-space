package bridge

import (
	"context"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door/out"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/reveal"
	"log/slog"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/environments"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/keptvars"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// ChannelKeptChanged tells every window the kept set changed (desktop only); the payload is a
// revision.
const ChannelKeptChanged = "kira:kept:changed"

type KeptChanged struct {
	Revision uint64 `json:"revision"`
}

// KeptRetention reads keptvars.Options.Retention per Put; a read failure falls back to the default
// with one warning.
func KeptRetention(settings out.Settings) func() time.Duration {
	var warn sync.Once
	return func() time.Duration {
		all, err := settings.Get(context.Background(), door.Empty{})
		if err != nil {
			warn.Do(func() {
				slog.Warn("temporary variables: read retention, using one hour", "scope", "keptvars", "err", err)
			})
			return keptvars.DefaultTTL
		}
		return time.Duration(all.DbMcp.KeptRetentionMinutes) * time.Minute
	}
}

// KeptVarsService is the Kept variables view's surface: list, read, clear; the store is memory
// only.
type KeptVarsService struct {
	Store *keptvars.Store
	// Settings gives the retention shown in the view.
	Settings out.Settings
	// TaskTitle names an ADE task for the scope label.
	TaskTitle func(taskID string) string
	// Auth gates Reveal; shared authorizer, so one grace window.
	Auth out.Auth
	// Staged reads a secret value a held result will keep.
	Staged StagedSecrets
}

// StagedSecrets is the broker's view of held values: *dbmcp.ApprovalBroker.
type StagedSecrets interface {
	StagedSecret(requestID, name string) (string, bool)
	DropStaged(requestID, name string) bool
}

// KeptEntryView is one live kept variable; a secret has no preview.
type KeptEntryView struct {
	ID               string    `json:"id"`
	Name             string    `json:"name"`
	Type             string    `json:"type"`
	Bytes            int       `json:"bytes"`
	Items            int       `json:"items"`
	Secret           bool      `json:"secret"`
	Source           KeptSrc   `json:"source"`
	CreatedAt        time.Time `json:"createdAt"`
	ExpiresAt        time.Time `json:"expiresAt"`
	Preview          string    `json:"preview"`
	PreviewTruncated bool      `json:"previewTruncated"`
	ScopeLabel       string    `json:"scopeLabel"`
	// Origin is the scheme://host[:port] a user value or secret.x exec curl value goes to.
	Origin string `json:"origin"`
}

type KeptSrc struct {
	Kind    string `json:"kind"`
	MCP     string `json:"mcp"`
	Tool    string `json:"tool"`
	Request string `json:"request"`
	Client  string `json:"client"`
	TaskID  string `json:"taskId,omitempty"`
}

type KeptList struct {
	Entries          []KeptEntryView `json:"entries"`
	RetentionMinutes int             `json:"retentionMinutes"`
}

func (s *KeptVarsService) List() (KeptList, error) {
	all, err := s.Settings.Get(context.Background(), door.Empty{})
	if err != nil {
		return KeptList{}, ipcerr.InternalErr(err)
	}
	metas := s.Store.List("")
	out := KeptList{Entries: make([]KeptEntryView, 0, len(metas)), RetentionMinutes: all.DbMcp.KeptRetentionMinutes}
	for _, m := range metas {
		v := KeptEntryView{
			ID: m.ID, Name: m.Name, Type: m.Type, Bytes: m.Bytes, Items: m.Items, Secret: m.Secret,
			Source:    KeptSrc{Kind: string(m.Source.Kind), MCP: m.Source.MCP, Tool: m.Source.Tool, Request: m.Source.Request, Client: m.Source.Client, TaskID: m.Source.TaskID},
			CreatedAt: m.CreatedAt, ExpiresAt: m.ExpiresAt, ScopeLabel: s.scopeLabel(m), Origin: m.Origin,
		}
		if !m.Secret {
			if e, ok := s.Store.ByID(m.ID); ok {
				v.Preview, v.PreviewTruncated = keptvars.Preview(e.Value, keptvars.PreviewBytes)
			}
		}
		out.Entries = append(out.Entries, v)
	}
	return out, nil
}

func (s *KeptVarsService) scopeLabel(m keptvars.Meta) string {
	if m.Scope == "external" {
		return "External clients"
	}
	if id := m.Source.TaskID; id != "" {
		if s.TaskTitle != nil {
			if title := s.TaskTitle(id); title != "" {
				return title
			}
		}
		return id
	}
	return m.Scope
}

type KeptValueArgs struct {
	ID string `json:"id"`
}

type KeptValue struct {
	JSON string `json:"json"`
	Type string `json:"type"`
}

// Value returns one full value; a secret is refused, it has its own reveal path.
func (s *KeptVarsService) Value(args KeptValueArgs) (KeptValue, error) {
	if args.ID == "" {
		return KeptValue{}, ipcerr.Required("id")
	}
	e, ok := s.Store.ByID(args.ID)
	if !ok {
		return KeptValue{}, ipcerr.NotFoundNamed("temporary variable")
	}
	if e.Secret {
		return KeptValue{}, ipcerr.Contract("a secret temporary variable is not shown here")
	}
	return KeptValue{JSON: string(e.Value), Type: e.Type}, nil
}

const keptRevealReason = "show a secret temporary value an agent request set."

// KeptRevealArgs names the entry; Confirmed counts only where the OS cannot authenticate.
type KeptRevealArgs struct {
	ID        string `json:"id"`
	Confirmed bool   `json:"confirmed"`
}

// KeptReveal carries a value only on outcome revealed (environments.RevealResult's).
type KeptReveal struct {
	Value   *string `json:"value"`
	Error   *string `json:"error"`
	Outcome string  `json:"outcome"`
}

// Reveal shows a secret kept value behind the connection-reveal gate; the renderer keeps the
// plaintext nowhere else.
func (s *KeptVarsService) Reveal(args KeptRevealArgs) (KeptReveal, error) {
	if args.ID == "" {
		return KeptReveal{}, ipcerr.Required("id")
	}
	res, err := s.reveal(args.Confirmed, func() (*string, error) {
		e, ok := s.Store.ByID(args.ID)
		if !ok {
			return nil, ipcerr.NotFoundNamed("temporary variable")
		}
		if !e.Secret {
			return nil, ipcerr.Contract("this temporary variable is not secret; it is shown in the list")
		}
		text := keptvars.SecretText(e)
		clear(e.Value)
		return &text, nil
	})
	if err == nil && res.Outcome == environments.OutcomeRevealed {
		slog.Info("secret revealed", "scope", "keptvars", "id", args.ID)
	}
	return res, err
}

// reveal runs fetch behind the local-auth gate.
func (s *KeptVarsService) reveal(confirmed bool, fetch func() (*string, error)) (KeptReveal, error) {
	outcome, value, err := reveal.Gated(context.Background(), s.Auth, keptRevealReason, confirmed, fetch)
	switch outcome {
	case reveal.Cancelled:
		return KeptReveal{Outcome: environments.OutcomeCancelled}, nil
	case reveal.ConfirmationRequired:
		return KeptReveal{Outcome: environments.OutcomeConfirmationRequired}, nil
	case reveal.AuthError:
		slog.Warn("local authentication errored before reveal", "scope", "keptvars", "err", err)
		msg := err.Error()
		return KeptReveal{Outcome: environments.OutcomeError, Error: &msg}, nil
	case reveal.FetchError:
		return KeptReveal{}, err
	}
	return KeptReveal{Outcome: environments.OutcomeRevealed, Value: value}, nil
}

// KeptRevealStagedArgs names a staged secret by request and name; Confirmed counts only where the
// OS cannot authenticate.
type KeptRevealStagedArgs struct {
	RequestID string `json:"requestId"`
	Name      string `json:"name"`
	Confirmed bool   `json:"confirmed"`
}

// RevealStaged shows a held secret behind the Reveal gate; it is unstored, gone once the result is
// sent or withheld.
func (s *KeptVarsService) RevealStaged(args KeptRevealStagedArgs) (KeptReveal, error) {
	if args.RequestID == "" {
		return KeptReveal{}, ipcerr.Required("requestId")
	}
	if args.Name == "" {
		return KeptReveal{}, ipcerr.Required("name")
	}
	return s.reveal(args.Confirmed, func() (*string, error) {
		text, ok := s.Staged.StagedSecret(args.RequestID, args.Name)
		if !ok {
			return nil, ipcerr.NotFoundNamed("secret value under review")
		}
		return &text, nil
	})
}

// KeptDropStagedArgs names a staged value by request and name.
type KeptDropStagedArgs struct {
	RequestID string `json:"requestId"`
	Name      string `json:"name"`
}

// DropStaged removes a held value: it is not stored and the agent is told the user declined.
func (s *KeptVarsService) DropStaged(args KeptDropStagedArgs) error {
	if args.RequestID == "" {
		return ipcerr.Required("requestId")
	}
	if args.Name == "" {
		return ipcerr.Required("name")
	}
	if !s.Staged.DropStaged(args.RequestID, args.Name) {
		return ipcerr.NotFoundNamed("value under review")
	}
	return nil
}

type KeptClearArgs struct {
	IDs []string `json:"ids"`
}

func (s *KeptVarsService) Clear(args KeptClearArgs) (int, error) {
	if len(args.IDs) == 0 {
		return 0, ipcerr.Required("ids")
	}
	return s.Store.Clear(args.IDs...), nil
}

func (s *KeptVarsService) ClearAll() (int, error) { return s.Store.ClearAll(), nil }
