package bridge

import (
	"log/slog"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/agentapi"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/apifiles"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appcore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/localauth"
	"github.com/kirathecat/kira-studio/internal/configfs"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/packages/theme/src/i18n"
)

const maxApiSecretBytes = 64 << 10

// ApiConfigService is the Api module's config surface: file status, secret names (never values) and
// write-only secret edits.
type ApiConfigService struct {
	Deps  appcore.Deps
	Files *apifiles.Store
	Agent *agentapi.Service
	// Auth gates UnlockVariables; the shared authorizer, so one grace window.
	Auth *localauth.Authorizer
}

// ApiSecretArgs saves one secret; the value is write-only.
type ApiSecretArgs struct {
	Name  string `json:"name"`
	Value string `json:"value"`
}

type ApiSecretNameArgs struct {
	Name string `json:"name"`
}

func (s *ApiConfigService) View() (apifiles.View, error) {
	v, err := s.Files.View()
	if err != nil {
		return apifiles.View{}, ipcerr.InternalErr(err)
	}
	return v, nil
}

// AgentAccess lists environments sharing variables with agents: names and hosts, never values.
func (s *ApiConfigService) AgentAccess() ([]agentapi.EnvView, error) {
	envs, err := s.Agent.Environments()
	if err != nil {
		return nil, ipcerr.InternalErr(err)
	}
	return envs, nil
}

// SetSecret seals one secret value; a store that cannot seal keeps its E_SECRET_STORE code.
func (s *ApiConfigService) SetSecret(args ApiSecretArgs) (apifiles.View, error) {
	if !apifiles.ValidSecretName(args.Name) {
		return apifiles.View{}, ipcerr.BadRequest(i18n.T("backend.core.agentSettings.secretName.body", nil))
	}
	if len(args.Value) == 0 || len(args.Value) > maxApiSecretBytes || strings.ContainsRune(args.Value, 0) {
		return apifiles.View{}, ipcerr.BadRequest(i18n.T("backend.core.agentSettings.secretValue.body", nil))
	}
	if err := s.Files.PutSecret(args.Name, args.Value); err != nil {
		return apifiles.View{}, ipcerr.Wrap(err)
	}
	emitApiData(s.Deps.Events, configChange())
	return s.View()
}

func (s *ApiConfigService) DeleteSecret(args ApiSecretNameArgs) (apifiles.View, error) {
	if err := s.Files.DeleteSecret(args.Name); err != nil {
		return apifiles.View{}, ipcerr.Wrap(err)
	}
	emitApiData(s.Deps.Events, configChange())
	return s.View()
}

const maxVariableEdits = 500

type ApiEditVariablesArgs struct {
	Edits []apifiles.VariableEdit `json:"edits"`
}

// EditVariables edits collection and environment files in place (comments and key order stay) and
// seals secrets; a problem file writes nothing.
func (s *ApiConfigService) EditVariables(args ApiEditVariablesArgs) (apifiles.View, error) {
	if len(args.Edits) == 0 || len(args.Edits) > maxVariableEdits {
		return apifiles.View{}, ipcerr.Contract("edits: between 1 and %d edits", maxVariableEdits)
	}
	if err := checkVariableEdits(args.Edits); err != nil {
		return apifiles.View{}, err
	}
	for _, e := range args.Edits {
		if e.Op == apifiles.OpUnlock {
			return apifiles.View{}, ipcerr.Contract("unlock goes through UnlockVariables")
		}
	}
	if err := s.Files.EditVariables(args.Edits); err != nil {
		return apifiles.View{}, apiFilesErr(err)
	}
	return s.View()
}

func tooBig(v *string) bool {
	return v != nil && (len(*v) > maxApiSecretBytes || strings.ContainsRune(*v, 0))
}

func checkVariableEdits(edits []apifiles.VariableEdit) error {
	for _, e := range edits {
		if e.OwnerID == "" {
			return ipcerr.Required("ownerId")
		}
		if tooBig(e.Value) {
			return ipcerr.BadRequest(i18n.T("backend.studio.apiFiles.valueTooLong.body", nil))
		}
		if tooBig(e.SecretValue) {
			return ipcerr.BadRequest(i18n.T("backend.core.agentSettings.secretValue.body", nil))
		}
		if tooBig(e.Description) {
			return ipcerr.BadRequest(i18n.T("backend.studio.apiFiles.descriptionTooLong.body", nil))
		}
	}
	return nil
}

// Outcomes of UnlockVariables, the vocabulary of every reveal gate.
const (
	UnlockDone                 = "done"
	UnlockCancelled            = "cancelled"
	UnlockConfirmationRequired = "confirmation-required"
)

const unlockReason = "unlock a saved variable value."

// ApiUnlockArgs unlocks secret variables; Confirmed counts only where the OS cannot authenticate.
type ApiUnlockArgs struct {
	Edits     []apifiles.VariableEdit `json:"edits"`
	Confirmed bool                    `json:"confirmed"`
}

// ApiUnlockResult names the gate's decision; View is set only when Outcome is done.
type ApiUnlockResult struct {
	Outcome string         `json:"outcome"`
	View    *apifiles.View `json:"view"`
}

// UnlockVariables writes secret values back to files as plain text behind the reveal gate; a
// declined prompt changes nothing.
func (s *ApiConfigService) UnlockVariables(args ApiUnlockArgs) (ApiUnlockResult, error) {
	if len(args.Edits) == 0 || len(args.Edits) > maxVariableEdits {
		return ApiUnlockResult{}, ipcerr.Contract("edits: between 1 and %d edits", maxVariableEdits)
	}
	if err := checkVariableEdits(args.Edits); err != nil {
		return ApiUnlockResult{}, err
	}
	edits := make([]apifiles.VariableEdit, len(args.Edits))
	for i, e := range args.Edits {
		if e.Op != apifiles.OpUnlock {
			return ApiUnlockResult{}, ipcerr.Contract("edits: every edit is an unlock")
		}
		// The renderer's flag never reaches the store; only the gate's grant sets it.
		e.Confirmed = true
		edits[i] = e
	}
	outcome, err := s.Auth.Authorize(unlockReason, args.Confirmed)
	if err != nil {
		slog.Warn("local authentication errored before unlock", "scope", "apiconfig", "err", err)
		return ApiUnlockResult{}, ipcerr.InternalErr(err)
	}
	switch outcome {
	case localauth.Cancelled:
		return ApiUnlockResult{Outcome: UnlockCancelled}, nil
	case localauth.Unavailable:
		return ApiUnlockResult{Outcome: UnlockConfirmationRequired}, nil
	}
	if err := s.Files.EditVariables(edits); err != nil {
		return ApiUnlockResult{}, apiFilesErr(err)
	}
	view, err := s.View()
	if err != nil {
		return ApiUnlockResult{}, err
	}
	slog.Info("secrets unlocked", "scope", "apiconfig", "count", len(edits))
	return ApiUnlockResult{Outcome: UnlockDone, View: &view}, nil
}

type ApiFileArgs struct {
	File string `json:"file"`
}

// ApiSaveFileArgs saves a file's whole text built on BaseHash.
type ApiSaveFileArgs struct {
	File     string `json:"file"`
	Text     string `json:"text"`
	BaseHash string `json:"baseHash"`
}

// ApiFormArgs is one form call: draft text and edits.
type ApiFormArgs struct {
	File  string          `json:"file"`
	Text  string          `json:"text"`
	Edits []configfs.Edit `json:"edits"`
}

func (s *ApiConfigService) File(args ApiFileArgs) (apifiles.FileDetail, error) {
	if args.File == "" {
		return apifiles.FileDetail{}, ipcerr.Required("file")
	}
	d, err := s.Files.FileText(args.File)
	if err != nil {
		return apifiles.FileDetail{}, apiFilesErr(err)
	}
	return d, nil
}

// SaveFile writes the text; invalid text is saved with its problem and the last good content keeps
// serving.
func (s *ApiConfigService) SaveFile(args ApiSaveFileArgs) (apifiles.FileDetail, error) {
	if args.File == "" {
		return apifiles.FileDetail{}, ipcerr.Required("file")
	}
	if args.BaseHash == "" {
		return apifiles.FileDetail{}, ipcerr.Required("baseHash")
	}
	d, err := s.Files.SaveFile(args.File, args.BaseHash, args.Text)
	if err != nil {
		return apifiles.FileDetail{}, apiFilesErr(err)
	}
	return d, nil
}

// Form applies edits to the draft and decodes it; stateless, the dialog saves the text with
// SaveFile.
func (s *ApiConfigService) Form(args ApiFormArgs) (configfs.FormResult, error) {
	if args.File == "" {
		return configfs.FormResult{}, ipcerr.Required("file")
	}
	if len(args.Text) > configfs.MaxFileBytes {
		return configfs.FormResult{}, ipcerr.BadRequest(configfs.ErrTooLarge.Error())
	}
	res, err := s.Files.Form(args.File, args.Text, args.Edits)
	if err != nil {
		return configfs.FormResult{}, apiFilesErr(err)
	}
	if len(res.Text) > configfs.MaxFileBytes {
		return configfs.FormResult{}, ipcerr.BadRequest(configfs.ErrTooLarge.Error())
	}
	return res, nil
}
