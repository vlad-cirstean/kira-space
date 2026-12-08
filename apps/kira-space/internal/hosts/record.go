// Package hosts holds the places a task can run besides Local: the host record and its store, and
// the Manager that owns one runner connection per host. Local is implicit (no record).
package hosts

import (
	"errors"
	"strings"
	"unicode/utf8"
)

// KindDocker is the only host kind this chapter. SSH adds `kind='ssh'` with an address and user.
const KindDocker = "docker"

// Image kinds.
const (
	// ImageKiraDev builds the `kira-dev` image Kira ships (embedded Dockerfile).
	ImageKiraDev = "kira-dev"
	// ImageCustom starts from a user-named base image.
	ImageCustom = "custom"
)

const (
	MaxNameLen     = 64
	MaxScriptBytes = 64 << 10
)

// Validation refusals. A caller maps each to its own message.
var (
	ErrName        = errors.New("hosts: name must be 1 to 64 characters")
	ErrKind        = errors.New("hosts: unknown host kind")
	ErrImageKind   = errors.New("hosts: unknown image kind")
	ErrBaseMissing = errors.New("hosts: custom image needs a base")
	ErrBaseSet     = errors.New("hosts: kira-dev image takes no base")
	ErrScriptSize  = errors.New("hosts: setup script is over 64 KiB")
	ErrSeedDepth   = errors.New("hosts: seed depth must be positive")
)

// ImageSpec says which image a host runs. There is no secret field by design: the script is shown
// in full in Settings and lands in an image layer.
type ImageSpec struct {
	Kind        string `json:"kind"`
	Base        string `json:"base,omitempty"`
	SetupScript string `json:"setupScript,omitempty"`
}

// Host is one Docker host: one container, many repos and tasks.
type Host struct {
	ID        string
	Name      string
	Kind      string
	Image     ImageSpec
	SeedDepth *int // nil: full history
	CreatedAt int64
	UpdatedAt int64
}

// Validate checks the fields a user edits.
func (h Host) Validate() error {
	if n := utf8.RuneCountInString(strings.TrimSpace(h.Name)); n < 1 || utf8.RuneCountInString(h.Name) > MaxNameLen {
		return ErrName
	}
	if h.Kind != KindDocker {
		return ErrKind
	}
	if h.SeedDepth != nil && *h.SeedDepth < 1 {
		return ErrSeedDepth
	}
	return h.Image.Validate()
}

// Validate checks an image spec on its own, so Settings can check before a host exists.
func (s ImageSpec) Validate() error {
	switch s.Kind {
	case ImageKiraDev:
		if s.Base != "" {
			return ErrBaseSet
		}
	case ImageCustom:
		if strings.TrimSpace(s.Base) == "" {
			return ErrBaseMissing
		}
	default:
		return ErrImageKind
	}
	if len(s.SetupScript) > MaxScriptBytes {
		return ErrScriptSize
	}
	return nil
}
