package bridge

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/blockcore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/environments"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// VariablesService serves the variable rows of collections and environments, their history and the
// gated reveal.
type VariablesService struct {
	Deps blockcore.Deps
}

// VariablesScopeArgs names one scope's owner: 'collection' or 'environment' plus that table's id.
type VariablesScopeArgs struct {
	Scope   model.VariableScope `json:"scope"`
	OwnerID string              `json:"ownerId"`
}

func validScope(scope model.VariableScope) error {
	if scope != model.VariableScopeCollection && scope != model.VariableScopeEnvironment {
		return ipcerr.Contract("scope must be 'collection' or 'environment'")
	}
	return nil
}

func (s *VariablesService) List(args VariablesScopeArgs) ([]model.Variable, error) {
	if err := validScope(args.Scope); err != nil {
		return nil, err
	}
	if args.OwnerID == "" {
		return nil, ipcerr.Required("ownerId")
	}
	if args.Scope == model.VariableScopeEnvironment {
		return ipcerr.InternalResult(s.Deps.Repos.Environments.Variables(args.OwnerID))
	}
	return ipcerr.InternalResult(s.Deps.Repos.Variables.List(args.OwnerID))
}

type VariablesHistoryArgs struct {
	VariableID string `json:"variableId"`
}

// History answers a variable's prior values; ids are unique across both tables, so the owner kind
// is not asked for.
func (s *VariablesService) History(args VariablesHistoryArgs) ([]model.VariableHistoryEntry, error) {
	if args.VariableID == "" {
		return nil, ipcerr.Required("variableId")
	}
	envHistory, err := s.Deps.Repos.Environments.History(args.VariableID)
	if err != nil {
		return nil, ipcerr.InternalErr(err)
	}
	if len(envHistory) > 0 {
		return envHistory, nil
	}
	return ipcerr.InternalResult(s.Deps.Repos.Variables.History(args.VariableID))
}

type VariablesRevealArgs struct {
	VariableID string `json:"variableId"`
	// Confirmed counts only when OS authentication is unavailable, as
	// ConnectionsRevealArgs.Confirmed does.
	Confirmed bool `json:"confirmed"`
}

// Reveal never errors; see environments.Service.Reveal.
func (s *VariablesService) Reveal(args VariablesRevealArgs) environments.RevealResult {
	if args.VariableID == "" {
		msg := "variableId is required"
		return environments.RevealResult{Outcome: environments.OutcomeError, Error: &msg}
	}
	return s.Deps.Environments.Reveal(args.VariableID, args.Confirmed)
}

type VariablesRevealHistoryArgs struct {
	HistoryID string `json:"historyId"`
	Confirmed bool   `json:"confirmed"`
}

func (s *VariablesService) RevealHistory(args VariablesRevealHistoryArgs) environments.RevealResult {
	if args.HistoryID == "" {
		msg := "historyId is required"
		return environments.RevealResult{Outcome: environments.OutcomeError, Error: &msg}
	}
	return s.Deps.Environments.RevealHistory(args.HistoryID, args.Confirmed)
}
