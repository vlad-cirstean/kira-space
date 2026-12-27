package environments

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/localauth"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/configfs"
)

// CollectionSecretOwner owns the collection files' secrets; apifiles seals them.
const CollectionSecretOwner = "api"

// SecretStore is one secret namespace: Secrets satisfies it.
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

// Deps is everything the service needs: the rows and secret namespace of each layer. The repos
// hold the Cipher only for a history entry's old sealed value.
type Deps struct {
	Env         *repos.EnvironmentsRepo
	Collections *repos.VariablesRepo
	Auth        Authorizer
	EnvSecrets  SecretStore
	CollSecrets SecretStore
}

// Service holds the precedence of environment over collection variables, the gated reveal and
// stage 2 substitution; bridge wraps its methods.
type Service struct {
	deps     Deps
	bindings BindingSource
}

// BindingSource reads a collection's binding; found is false for an id with no collection (a
// scratch request), which reads the active environment.
type BindingSource func(collectionID string) (b Binding, found bool, err error)

// UseBindings wires where collection bindings come from; apifiles imports this package, so the
// store is handed in after both exist.
func (s *Service) UseBindings(src BindingSource) { s.bindings = src }

// NewService takes the *localauth.Authorizer app wiring also passes connections.Service, so the
// 5-minute reveal grace is shared.
func NewService(env *repos.EnvironmentsRepo, collections *repos.VariablesRepo, auth *localauth.Authorizer, envSecrets, collSecrets SecretStore) *Service {
	return &Service{deps: Deps{Env: env, Collections: collections, Auth: auth, EnvSecrets: envSecrets, CollSecrets: collSecrets}}
}
