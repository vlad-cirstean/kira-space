// Package apivars is the gated secret reveal and stage 2 of {{name}} substitution, run after
// op.SetCommand so no decrypted credential reaches op_log.command.
package apivars

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/localauth"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/configfs"
)

// SecretStore is the Api secret namespace: apifiles.Secrets satisfies it.
type SecretStore interface {
	// Snapshot resolves ${secret:name} for one send; it decrypts once.
	Snapshot() configfs.SecretSource
	// Reveal opens one value by name.
	Reveal(name string) (string, error)
}

// Authorizer is connections.Service's seam, redeclared so tests inject outcomes without a real
// clock or OS-auth probe.
type Authorizer interface {
	Authorize(reason string, confirmed bool) (localauth.Outcome, error)
}

// Deps is everything the service needs; Repo holds the Cipher only for a history entry's old sealed
// value.
type Deps struct {
	Repo    *repos.VariablesRepo
	Auth    Authorizer
	Secrets SecretStore
}

// Service holds variables, the gated reveal and stage 2 substitution; bridge/variables.go wraps its
// methods.
type Service struct {
	deps Deps
}

// New takes the *localauth.Authorizer main.go also passes connections.Service, so the 5-minute
// reveal grace is shared.
func New(repo *repos.VariablesRepo, auth *localauth.Authorizer, secrets SecretStore) *Service {
	return &Service{deps: Deps{Repo: repo, Auth: auth, Secrets: secrets}}
}
