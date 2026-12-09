package environments

import (
	"fmt"
	"strings"

	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// Binding says which environment a consumer reads: none, the app-wide active one, or one pinned by
// id (the file stem).
type Binding string

const (
	// BindingOff reads no environment; the default of every consumer.
	BindingOff Binding = "off"
	// BindingActive reads the active environment at use time.
	BindingActive Binding = "active"
)

// ParseBinding reads a binding as a file or tab stores it; "" is off.
func ParseBinding(raw string) (Binding, error) {
	switch raw {
	case "", string(BindingOff):
		return BindingOff, nil
	case string(BindingActive):
		return BindingActive, nil
	}
	if _, ok := StemOf(raw+FileExt, FileExt); !ok {
		return "", fmt.Errorf("environments: %q is not off, active or an environment id", raw)
	}
	return Binding(raw), nil
}

// EnvironmentID is the environment the binding names, given the environment active at use time
// (the caller's per-tab override included); "" is none.
func (b Binding) EnvironmentID(activeID string) string {
	switch b {
	case BindingOff, "":
		return ""
	case BindingActive:
		return activeID
	}
	return string(b)
}

// Pinned reports a binding that names one environment.
func (b Binding) Pinned() bool { return b != BindingOff && b != BindingActive && b != "" }

// Resolve answers the environment row id a use reads. A pinned id names the file stem, so it maps
// to the row through the list; one naming no environment fails the use.
func (s *Service) Resolve(b Binding, activeID string) (string, error) {
	if !b.Pinned() {
		return b.EnvironmentID(activeID), nil
	}
	list, err := s.deps.Env.ListEnvironments()
	if err != nil {
		return "", err
	}
	for _, e := range list {
		if strings.TrimSuffix(e.File, FileExt) == string(b) {
			return e.ID, nil
		}
	}
	return "", ipcerr.NotFoundNamed("environment " + string(b))
}

// environmentFor is the environment a send in collectionID reads, given the one active for the
// caller; an empty collection id is a scratch request and reads the active one.
func (s *Service) environmentFor(collectionID, active string) (string, error) {
	if collectionID == "" || s.bindings == nil {
		return active, nil
	}
	b, found, err := s.bindings(collectionID)
	if err != nil {
		return "", err
	}
	if !found {
		return active, nil
	}
	return s.Resolve(b, active)
}
