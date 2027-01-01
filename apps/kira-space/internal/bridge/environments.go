package bridge

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/agentapi"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/blockcore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/environments"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/palette"
)

// EnvironmentsService serves the environment list, its lifecycle, the active selection and the
// variables a request reads.
type EnvironmentsService struct {
	Deps  blockcore.Deps
	Files *environments.Store
	Agent *agentapi.Service
}

func (s *EnvironmentsService) List() ([]model.Environment, error) {
	return ipcerr.InternalResult(s.Deps.Repos.Environments.ListEnvironments())
}

type EnvironmentsCreateArgs struct {
	Name        string `json:"name"`
	Description string `json:"description"`
	Color       string `json:"color"`
}

// Create writes a new environment file; a color of "none" writes none.
func (s *EnvironmentsService) Create(args EnvironmentsCreateArgs) (model.Environment, error) {
	if args.Name == "" {
		return model.Environment{}, ipcerr.T(ipcerr.CodeBadRequest, "backend.studio.validation.nameRequired.body", nil)
	}
	if !palette.Valid(args.Color) {
		return model.Environment{}, ipcerr.Contract("invalid color")
	}
	color := args.Color
	if color == "none" {
		color = ""
	}
	id, err := s.Files.Create(environments.File{Name: args.Name, Description: args.Description, Color: color})
	if err != nil {
		return model.Environment{}, apiFilesErr(err)
	}
	return s.byID(id)
}

func (s *EnvironmentsService) byID(id string) (model.Environment, error) {
	envs, err := s.Deps.Repos.Environments.ListEnvironments()
	if err != nil {
		return model.Environment{}, ipcerr.InternalErr(err)
	}
	for _, e := range envs {
		if e.ID == id {
			return e, nil
		}
	}
	return model.Environment{}, ipcerr.NotFound("environment " + id + " does not exist")
}

type EnvironmentsIDArgs struct {
	ID string `json:"id"`
}

// Delete removes the environment's file.
func (s *EnvironmentsService) Delete(args EnvironmentsIDArgs) error {
	if args.ID == "" {
		return ipcerr.Required("id")
	}
	return apiFilesErr(s.Files.Delete(args.ID))
}

type EnvironmentsReorderArgs struct {
	IDs []string `json:"ids"`
}

// Reorder puts listed environments first, in that order; omitted ids keep their order after.
func (s *EnvironmentsService) Reorder(args EnvironmentsReorderArgs) error {
	if len(args.IDs) == 0 {
		return ipcerr.Required("ids")
	}
	return apiFilesErr(s.Files.Reorder(args.IDs))
}

// Duplicate copies the environment file under a free name, secrets included.
func (s *EnvironmentsService) Duplicate(args EnvironmentsIDArgs) (model.Environment, error) {
	if args.ID == "" {
		return model.Environment{}, ipcerr.Required("id")
	}
	id, err := s.Files.Duplicate(args.ID)
	if err != nil {
		return model.Environment{}, apiFilesErr(err)
	}
	return s.byID(id)
}

// SetActive's id may be "" to select "No environment".
func (s *EnvironmentsService) SetActive(args EnvironmentsIDArgs) error {
	if err := s.Deps.Repos.Environments.SetActive(args.ID); err != nil {
		return ipcerr.InternalErr(err)
	}
	emitEnvironments(s.Deps.Out.Events, environmentsChange())
	return nil
}

// AgentAccess lists environments sharing variables with agents: names and hosts, never values.
func (s *EnvironmentsService) AgentAccess() ([]agentapi.EnvView, error) {
	envs, err := s.Agent.Environments()
	if err != nil {
		return nil, ipcerr.InternalErr(err)
	}
	return envs, nil
}

// EnvironmentsEffectiveArgs names what a request reads; either id may be "". EnvironmentID is the
// environment active for the caller; the collection's binding decides whether it applies.
type EnvironmentsEffectiveArgs struct {
	EnvironmentID string `json:"environmentId"`
	CollectionID  string `json:"collectionId"`
}

// Effective answers the variables a request in the collection reads under the environment, by
// precedence; a secret carries no value.
func (s *EnvironmentsService) Effective(args EnvironmentsEffectiveArgs) ([]environments.EffectiveVariable, error) {
	return ipcerr.InternalResult(s.Deps.Environments.EffectiveFor(args.CollectionID, args.EnvironmentID))
}
