package bridge

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/blockcore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/connections"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

type ConnectionsService struct {
	Deps blockcore.Deps
}

func (s *ConnectionsService) List() ([]model.ConnectionSummary, error) {
	return s.Deps.Connections.List()
}

// ConnectionsCreateArgs is the connection form itself; the alias keeps the wire JSON flat.
type ConnectionsCreateArgs = connections.Input

func (s *ConnectionsService) Create(input ConnectionsCreateArgs) (model.ConnectionSummary, error) {
	return s.Deps.Connections.Create(input)
}

// ConnectionsCredentialsArgs updates a fields-mode connection's username and password; a nil field
// stays.
type ConnectionsCredentialsArgs struct {
	ID       string  `json:"id"`
	Username *string `json:"username"`
	Password *string `json:"password"`
}

// UpdateCredentials edits the file's username and seals the password under the secret it names; a
// live connection reconnects.
func (s *ConnectionsService) UpdateCredentials(args ConnectionsCredentialsArgs) error {
	if args.ID == "" {
		return ipcerr.Required("id")
	}
	return s.Deps.Connections.UpdateCredentials(args.ID, args.Username, args.Password)
}

type ConnectionsIDArgs struct {
	ID string `json:"id"`
}

func (s *ConnectionsService) Duplicate(args ConnectionsIDArgs) (model.ConnectionSummary, error) {
	if args.ID == "" {
		return model.ConnectionSummary{}, ipcerr.Required("id")
	}
	return s.Deps.Connections.Duplicate(args.ID)
}

// DismissMcpNotice keeps a held connection closed and drops its notice.
func (s *ConnectionsService) DismissMcpNotice(args ConnectionsIDArgs) error {
	if args.ID == "" {
		return ipcerr.Required("id")
	}
	return s.Deps.Connections.DismissMcpNotice(args.ID)
}

func (s *ConnectionsService) Delete(args ConnectionsIDArgs) error {
	if args.ID == "" {
		return ipcerr.Required("id")
	}
	return s.Deps.Connections.Remove(args.ID)
}

type ConnectionsReorderArgs struct {
	IDs []string `json:"ids"`
}

func (s *ConnectionsService) Reorder(args ConnectionsReorderArgs) ([]model.ConnectionSummary, error) {
	return s.Deps.Connections.Reorder(args.IDs)
}

// ConnectionsRevealArgs adds Confirmed to the id, so Reveal does not share ConnectionsIDArgs.
type ConnectionsRevealArgs struct {
	ID string `json:"id"`
	// Confirmed counts only when OS authentication is unavailable; connections.Service.Reveal's
	// Authorizer enforces that.
	Confirmed bool `json:"confirmed"`
}

// Reveal never errors: undecryptable secrets, declined prompts and required confirmations come back
// as RevealResult.Outcome.
func (s *ConnectionsService) Reveal(args ConnectionsRevealArgs) connections.RevealResult {
	if args.ID == "" {
		msg := "id is required"
		return connections.RevealResult{Outcome: "error", Error: &msg}
	}
	return s.Deps.Connections.Reveal(args.ID, args.Confirmed)
}

// Test never errors: failure comes back inside TestResult; it tests the saved file.
func (s *ConnectionsService) Test(args ConnectionsIDArgs) connections.TestResult {
	if args.ID == "" {
		msg := "id is required"
		return connections.TestResult{Error: &msg}
	}
	return s.Deps.Connections.Test(args.ID)
}

func (s *ConnectionsService) Connect(args ConnectionsIDArgs) (model.ConnectionState, error) {
	if args.ID == "" {
		return model.ConnectionState{}, ipcerr.Required("id")
	}
	return s.Deps.Connections.Connect(args.ID)
}

func (s *ConnectionsService) Disconnect(args ConnectionsIDArgs) (model.ConnectionState, error) {
	if args.ID == "" {
		return model.ConnectionState{}, ipcerr.Required("id")
	}
	return s.Deps.Connections.Disconnect(args.ID)
}

func (s *ConnectionsService) States() ([]model.ConnectionState, error) {
	return s.Deps.Connections.States(), nil
}

type SecretStorageStatus struct {
	Available        bool    `json:"available"`
	Backend          string  `json:"backend"`
	InsecureFallback bool    `json:"insecureFallback"`
	Reason           *string `json:"reason"`
}

// SecretsStatus reports the Keychain-backed cipher's status; secrets.Status has identical fields.
func (s *ConnectionsService) SecretsStatus() (SecretStorageStatus, error) {
	return SecretStorageStatus(s.Deps.Connections.SecretsStatus()), nil
}
