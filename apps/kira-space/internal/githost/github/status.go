package github

import "time"

// Status is the four-kind union; callers need the class, errors.go classify keeps HTTP status and
// exit code.
type Status struct {
	Kind string `json:"kind"` // "ok" | "notFound" | "unauthenticated" | "forbidden"
	// Path is the resolved `gh` path, set only for "ok".
	Path string `json:"path,omitempty"`
	// Version is `gh --version`'s string, set only for "ok".
	Version string `json:"version,omitempty"`
	// Host is the host probed.
	Host string `json:"host,omitempty"`
	// Account is the `gh auth status` login, set only for "ok".
	Account string   `json:"account,omitempty"`
	Probed  []string `json:"probed,omitempty"`
	// Reason is the user-facing detail; empty for "ok".
	Reason string `json:"reason,omitempty"`
	// ResetAt is when a rate limited call may retry; zero if unsaid.
	ResetAt time.Time `json:"-"`
	// Gone marks a repository GitHub reports as not found or not visible.
	Gone bool `json:"-"`
}

// OK reports whether s is a successful probe.
func (s Status) OK() bool { return s.Kind == "ok" }

const (
	KindOK              = "ok"
	KindNotFound        = "notFound"
	KindUnauthenticated = "unauthenticated"
	KindForbidden       = "forbidden"
)
