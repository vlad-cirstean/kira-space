// Package keptvars is the test copy of the wire types of apps/kira-space/internal/keptvars.
package keptvars

import (
	"time"
)

type SourceKind string

type Source struct {
	Kind      SourceKind `json:"kind"`
	MCP       string     `json:"mcp"`
	Tool      string     `json:"tool"`
	Request   string     `json:"request"`
	Client    string     `json:"client"`
	TaskID    string     `json:"taskId,omitempty"`
	SessionID string     `json:"sessionId,omitempty"`
}

type Meta struct {
	ID        string    `json:"id"`
	Scope     string    `json:"scope"`
	Name      string    `json:"name"`
	Type      string    `json:"type"`
	Bytes     int       `json:"bytes"`
	Items     int       `json:"items"`
	Secret    bool      `json:"secret"`
	Source    Source    `json:"source"`
	CreatedAt time.Time `json:"createdAt"`
	ExpiresAt time.Time `json:"expiresAt"`
	Origin    string    `json:"origin,omitempty"`
}

const KindPlain = "plain"
const KindSecret = "secret"
const SourceScript SourceKind = "script"
const SourceUser SourceKind = "user"
const MaxValueBytes = 1048576
const MaxScopeEntries = 64
const MaxStoreEntries = 512
const MaxStoreBytes = 33554432
const PreviewBytes = 2048
const StagedIDPrefix = "staged:"
