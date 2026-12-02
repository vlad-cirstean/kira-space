package model

import (
	"fmt"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execrules"
	"github.com/kirathecat/kira-studio/internal/appsettings"
)

type DataSettings struct {
	DefaultPageSize int `json:"defaultPageSize"`
}

type CacheSettings struct {
	L2BudgetMb int `json:"l2BudgetMb"`
}

// DbMcpSettings is the embedded DB MCP server instance's persisted on/off record
// (internal/bridge/dbmcp.go owns the actual start/stop side effect).
type DbMcpSettings struct {
	ServerEnabled bool `json:"serverEnabled"`
	// PreviewResponses holds each run_query result for the user's review before the AI client gets it.
	PreviewResponses bool `json:"previewResponses"`
	// FocusOnApproval brings the window forward when a query or result waits for approval.
	FocusOnApproval bool `json:"focusOnApproval"`
	// APIRequests lists the API request tools to agents.
	APIRequests bool `json:"apiRequests"`
	// APIApproval is "always" (each request waits for the user) or "never".
	APIApproval string `json:"apiApproval"`
	// ExecRules gate every exec CLI (curl, kubectl) and api_request by tool, verb, target and effect:
	// deny refuses, allow runs without a card, ask always raises one.
	ExecRules []execrules.Rule `json:"execRules"`
	// ExecDefaults is the action per tool and effect when no rule matches; a missing tool uses its built-in.
	ExecDefaults map[string]execcmd.Levels `json:"execDefaults"`
	// ExecReview holds a tool's result for the user's review per effect; a missing tool sends.
	ExecReview map[string]execcmd.ReviewClasses `json:"execReview"`
	// ExecRulesInvalid is read-only: the stored rules or defaults failed to decode or compile, so both read
	// empty and every exec and api_request decision refuses until a valid Set replaces them.
	ExecRulesInvalid bool `json:"execRulesInvalid"`
	// KeptRetentionMinutes is how long a kept variable lives, 5 to 240. It applies to values kept later.
	KeptRetentionMinutes int `json:"keptRetentionMinutes"`
	// APIScripts lets agents attach JavaScript to api_request (prepare the request, transform the result).
	APIScripts bool `json:"apiScripts"`
	// APIReviewResponses holds api_request responses for the user's review; an environment can override it.
	APIReviewResponses bool `json:"apiReviewResponses"`
	// KubeReviewResponses holds kube_read list, describe and logs results for the user's
	// review; a cluster can override it.
	KubeReviewResponses bool `json:"kubeReviewResponses"`
	// ExecTool lists the exec tool to agents; off by default.
	ExecTool bool `json:"execTool"`
	// ExecUnknown is what exec does with a command outside the exec list (curl, kubectl): ask raises the card,
	// deny refuses it before any prompt.
	ExecUnknown string `json:"execUnknown"`
}

// ApiSettings mirrors packages/shared/domain/settings.ts's apiSettingsSchema — the
// seven request settings that used to be httpclient package constants (internal/httpclient's own
// options.go states the coupling back at this file: its normalize() defaults must equal
// DefaultSettings().Api field for field). HTTPVersion is "1.1" | "2"; RequestTimeoutMs is
// milliseconds, 0 = none; MaxResponseMb is whole MB, 0 = unlimited.
type ApiSettings struct {
	HTTPVersion      string `json:"httpVersion"`
	RequestTimeoutMs int    `json:"requestTimeoutMs"`
	MaxResponseMb    int    `json:"maxResponseMb"`
	SSLVerify        bool   `json:"sslVerify"`
	FollowRedirects  bool   `json:"followRedirects"`
	MaxRedirects     int    `json:"maxRedirects"`
	DisableCookieJar bool   `json:"disableCookieJar"`
}

// DataPatch and CachePatch mirror settings.ts's `.partial()` per-section patch shapes — every leaf
// is optional, present only when the caller means to change it (SettingsRepo.Set writes only
// the leaves patched). Appearance's own patch shape is appsettings.AppearancePatch.
type DataPatch struct {
	DefaultPageSize *int `json:"defaultPageSize,omitempty"`
}

type CachePatch struct {
	L2BudgetMb *int `json:"l2BudgetMb,omitempty"`
}

// ApiPatch mirrors ApiSettings' own `.partial()` shape (P90 item 1).
type ApiPatch struct {
	HTTPVersion      *string `json:"httpVersion,omitempty"`
	RequestTimeoutMs *int    `json:"requestTimeoutMs,omitempty"`
	MaxResponseMb    *int    `json:"maxResponseMb,omitempty"`
	SSLVerify        *bool   `json:"sslVerify,omitempty"`
	FollowRedirects  *bool   `json:"followRedirects,omitempty"`
	MaxRedirects     *int    `json:"maxRedirects,omitempty"`
	DisableCookieJar *bool   `json:"disableCookieJar,omitempty"`
}

// DbMcpPatch mirrors DbMcpSettings' own `.partial()` shape (M1 §6.2).
type DbMcpPatch struct {
	ServerEnabled    *bool                             `json:"serverEnabled,omitempty"`
	PreviewResponses *bool                             `json:"previewResponses,omitempty"`
	FocusOnApproval  *bool                             `json:"focusOnApproval,omitempty"`
	APIRequests      *bool                             `json:"apiRequests,omitempty"`
	APIApproval      *string                           `json:"apiApproval,omitempty"`
	ExecRules        *[]execrules.Rule                 `json:"execRules,omitempty"`
	ExecDefaults     *map[string]execcmd.Levels        `json:"execDefaults,omitempty"`
	ExecReview       *map[string]execcmd.ReviewClasses `json:"execReview,omitempty"`
	// KeptRetentionMinutes is range checked, 5 to 240.
	KeptRetentionMinutes *int  `json:"keptRetentionMinutes,omitempty"`
	APIScripts           *bool `json:"apiScripts,omitempty"`
	APIReviewResponses   *bool `json:"apiReviewResponses,omitempty"`
	KubeReviewResponses  *bool `json:"kubeReviewResponses,omitempty"`
	ExecTool             *bool `json:"execTool,omitempty"`
	// ExecUnknown is ask or deny.
	ExecUnknown *string `json:"execUnknown,omitempty"`
}

// ValidHTTPVersion mirrors settings.ts's HTTP_VERSIONS — Go's HTTP/1 *is* 1.1, so "1" is never a
// member (internal/httpclient/options.go's own comment states why).
func ValidHTTPVersion(v string) bool {
	return v == "1.1" || v == "2"
}

// ValidAPIApproval mirrors settings.ts's apiApproval enum.
func ValidAPIApproval(v string) bool {
	return v == "always" || v == "never"
}

// ValidPageSize mirrors settings.ts's pageSizeSchema (shared with tabs.ts's per-kind page sizes).
func ValidPageSize(v int) bool {
	switch v {
	case 10, 100, 1000, 10000:
		return true
	default:
		return false
	}
}

// InRange (settings.ts's z.number().int().min(lo).max(hi)), ValidRowDensity and ValidLogLevel
// moved to appsettings — this file's own remaining bounds
// (Data/Cache/Advanced/Api are all per-app-only sections) are built on appsettings.InRange
// directly rather than a redundant local copy.
var (
	validL2BudgetMb = appsettings.InRange(8, 1024)
	// P90 §2.1: settings.ts's own REQUEST_TIMEOUT_MS_RANGE/MAX_RESPONSE_MB_RANGE/MAX_REDIRECTS_RANGE.
	validRequestTimeoutMs = appsettings.InRange(0, 3_600_000)
	validMaxResponseMb    = appsettings.InRange(0, 2048)
	validMaxRedirects     = appsettings.InRange(0, 100)
	// ValidKeptRetentionMinutes is the range of dbMcp.keptRetentionMinutes.
	ValidKeptRetentionMinutes = appsettings.InRange(5, 240)
)

func validateDataSection(d *DataPatch) error {
	if d != nil && d.DefaultPageSize != nil && !ValidPageSize(*d.DefaultPageSize) {
		return fmt.Errorf("model: data.defaultPageSize: invalid value %d", *d.DefaultPageSize)
	}
	return nil
}

func validateCacheSection(c *CachePatch) error {
	if c != nil && c.L2BudgetMb != nil && !validL2BudgetMb(*c.L2BudgetMb) {
		return fmt.Errorf("model: cache.l2BudgetMb: out of range value %d", *c.L2BudgetMb)
	}
	return nil
}

func validateApiSection(a *ApiPatch) error {
	if a == nil {
		return nil
	}
	if a.HTTPVersion != nil && !ValidHTTPVersion(*a.HTTPVersion) {
		return fmt.Errorf("model: api.httpVersion: invalid value %q", *a.HTTPVersion)
	}
	if a.RequestTimeoutMs != nil && !validRequestTimeoutMs(*a.RequestTimeoutMs) {
		return fmt.Errorf("model: api.requestTimeoutMs: out of range value %d", *a.RequestTimeoutMs)
	}
	if a.MaxResponseMb != nil && !validMaxResponseMb(*a.MaxResponseMb) {
		return fmt.Errorf("model: api.maxResponseMb: out of range value %d", *a.MaxResponseMb)
	}
	if a.MaxRedirects != nil && !validMaxRedirects(*a.MaxRedirects) {
		return fmt.Errorf("model: api.maxRedirects: out of range value %d", *a.MaxRedirects)
	}
	return nil
}

func validateDbMcpSection(d *DbMcpPatch) error {
	if d != nil && d.APIApproval != nil && !ValidAPIApproval(*d.APIApproval) {
		return fmt.Errorf("model: dbMcp.apiApproval: invalid value %q", *d.APIApproval)
	}
	if d != nil && d.ExecUnknown != nil && !execrules.ValidUnknown(*d.ExecUnknown) {
		return fmt.Errorf("model: dbMcp.execUnknown: invalid value %q", *d.ExecUnknown)
	}
	if d != nil && d.KeptRetentionMinutes != nil && !ValidKeptRetentionMinutes(*d.KeptRetentionMinutes) {
		return fmt.Errorf("model: dbMcp.keptRetentionMinutes: out of range value %d", *d.KeptRetentionMinutes)
	}
	if d != nil && d.ExecRules != nil {
		if _, err := execrules.Compile(*d.ExecRules, nil); err != nil {
			return fmt.Errorf("model: dbMcp.execRules: %w", err)
		}
	}
	if d != nil && d.ExecDefaults != nil {
		if _, err := execrules.Compile(nil, *d.ExecDefaults); err != nil {
			return fmt.Errorf("model: dbMcp.execDefaults: %w", err)
		}
	}
	return nil
}
