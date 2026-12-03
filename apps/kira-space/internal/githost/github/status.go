package github

import "time"

// Status is the four-kind union (ok, notFound, unauthenticated, forbidden); failure detail lives in Reason.
// Callers need the class, never the HTTP status or exit code (errors.go classify keeps those).
type Status struct {
	Kind string `json:"kind"` // "ok" | "notFound" | "unauthenticated" | "forbidden"
	// Path is the resolved `gh` binary path, set only for "ok".
	Path string `json:"path,omitempty"`
	// Version is `gh --version`'s version string, set only for "ok".
	Version string `json:"version,omitempty"`
	// Host is the host probed ("github.com" or a GHES hostname), set once probing knows it.
	Host string `json:"host,omitempty"`
	// Account is the `gh auth status` login, set only for "ok"; informational.
	Account string `json:"account,omitempty"`
	// Probed lists candidate paths in probe order, set only for "notFound".
	Probed []string `json:"probed,omitempty"`
	// Reason is the human-readable detail; the one place an HTTP status or exit code becomes user-facing text. Empty for "ok".
	Reason string `json:"reason,omitempty"`
	// ResetAt is when a rate limited call may be retried; zero when GitHub did not say.
	ResetAt time.Time `json:"-"`
	// Gone marks a repository GitHub reports as not found or not visible.
	Gone bool `json:"-"`
}

// OK reports whether s represents a successful probe/call.
func (s Status) OK() bool { return s.Kind == "ok" }

const (
	KindOK              = "ok"
	KindNotFound        = "notFound"
	KindUnauthenticated = "unauthenticated"
	KindForbidden       = "forbidden"
)
