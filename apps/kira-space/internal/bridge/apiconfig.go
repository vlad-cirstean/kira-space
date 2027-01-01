package bridge

import (
	"context"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/blockcore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door/out"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/reveal"
	"log/slog"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/apifiles"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/environments"
	"github.com/kirathecat/kira-studio/internal/configfs"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/secrets"
	"github.com/kirathecat/kira-studio/packages/theme/src/i18n"
)

const maxApiSecretBytes = 64 << 10

// ApiConfigService is the Api module's config surface: file status, secret names (never values) and
// write-only secret edits, over the collection and environment files together.
type ApiConfigService struct {
	Deps  blockcore.Deps
	Files *apifiles.Store
	Env   *environments.Store
}

// ApiConfigFile is one collection or environment file's status.
type ApiConfigFile struct {
	File     string                `json:"file"`
	Kind     string                `json:"kind"`
	Path     string                `json:"path"`
	Name     string                `json:"name"`
	Problem  *configfs.ViewProblem `json:"problem"`
	LastGood bool                  `json:"lastGood"`
	// Skipped lists items a partly loaded collection left out.
	Skipped []apifiles.SkippedView `json:"skipped"`
}

// ApiConfigSecret is one secret name of one owner: "api" for collections, "environments" for
// environments.
type ApiConfigSecret struct {
	Owner      string `json:"owner"`
	Name       string `json:"name"`
	Set        bool   `json:"set"`
	Referenced bool   `json:"referenced"`
}

// ApiConfigView is everything the Api config panels show.
type ApiConfigView struct {
	Dir             string            `json:"dir"`
	EnvironmentsDir string            `json:"environmentsDir"`
	Files           []ApiConfigFile   `json:"files"`
	Secrets         []ApiConfigSecret `json:"secrets"`
	Storage         secrets.Status    `json:"storage"`
}

func configView(files *apifiles.Store, env *environments.Store) (ApiConfigView, error) {
	cv, err := files.View()
	if err != nil {
		return ApiConfigView{}, ipcerr.InternalErr(err)
	}
	ev, err := env.View()
	if err != nil {
		return ApiConfigView{}, ipcerr.InternalErr(err)
	}
	out := ApiConfigView{
		Dir: cv.Dir, EnvironmentsDir: ev.Dir, Storage: cv.Storage,
		Files: make([]ApiConfigFile, 0, len(cv.Files)+len(ev.Files)), Secrets: make([]ApiConfigSecret, 0, len(cv.Secrets)+len(ev.Secrets)),
	}
	for _, f := range cv.Files {
		out.Files = append(out.Files, ApiConfigFile{File: f.File, Kind: f.Kind, Path: f.Path, Name: f.Name, Problem: f.Problem, LastGood: f.LastGood, Skipped: f.Skipped})
	}
	for _, f := range ev.Files {
		out.Files = append(out.Files, ApiConfigFile{File: f.File, Kind: f.Kind, Path: f.Path, Name: f.Name, Problem: f.Problem, LastGood: f.LastGood, Skipped: []apifiles.SkippedView{}})
	}
	for _, sv := range cv.Secrets {
		out.Secrets = append(out.Secrets, ApiConfigSecret{Owner: environments.CollectionSecretOwner, Name: sv.Name, Set: sv.Set, Referenced: sv.Referenced})
	}
	for _, sv := range ev.Secrets {
		out.Secrets = append(out.Secrets, ApiConfigSecret{Owner: environments.SecretOwner, Name: sv.Name, Set: sv.Set, Referenced: sv.Referenced})
	}
	return out, nil
}

func (s *ApiConfigService) View() (ApiConfigView, error) { return configView(s.Files, s.Env) }

// ApiSecretArgs saves one secret; the value is write-only. Owner is "api" (default) or
// "environments".
type ApiSecretArgs struct {
	Name  string `json:"name"`
	Value string `json:"value"`
	Owner string `json:"owner"`
}

type ApiSecretNameArgs struct {
	Name  string `json:"name"`
	Owner string `json:"owner"`
}

type secretStore interface {
	PutSecret(name, value string) error
	DeleteSecret(name string) error
}

func (s *ApiConfigService) storeOf(owner string) (secretStore, error) {
	switch owner {
	case "", environments.CollectionSecretOwner:
		return s.Files, nil
	case environments.SecretOwner:
		return s.Env, nil
	}
	return nil, ipcerr.Contract("owner must be 'api' or 'environments'")
}

// SetSecret seals one secret value; a store that cannot seal keeps its E_SECRET_STORE code.
func (s *ApiConfigService) SetSecret(args ApiSecretArgs) (ApiConfigView, error) {
	store, err := s.storeOf(args.Owner)
	if err != nil {
		return ApiConfigView{}, err
	}
	if !environments.ValidSecretName(args.Name) {
		return ApiConfigView{}, ipcerr.BadRequest(i18n.T("backend.core.agentSettings.secretName.body", nil))
	}
	if len(args.Value) == 0 || len(args.Value) > maxApiSecretBytes || strings.ContainsRune(args.Value, 0) {
		return ApiConfigView{}, ipcerr.BadRequest(i18n.T("backend.core.agentSettings.secretValue.body", nil))
	}
	if err := store.PutSecret(args.Name, args.Value); err != nil {
		return ApiConfigView{}, ipcerr.Wrap(err)
	}
	s.emitConfig(args.Owner)
	return s.View()
}

func (s *ApiConfigService) DeleteSecret(args ApiSecretNameArgs) (ApiConfigView, error) {
	store, err := s.storeOf(args.Owner)
	if err != nil {
		return ApiConfigView{}, err
	}
	if err := store.DeleteSecret(args.Name); err != nil {
		return ApiConfigView{}, ipcerr.Wrap(err)
	}
	s.emitConfig(args.Owner)
	return s.View()
}

func (s *ApiConfigService) emitConfig(owner string) {
	if owner == environments.SecretOwner {
		emitEnvironments(s.Deps.Out.Events, configChange())
		return
	}
	emitApiData(s.Deps.Out.Events, configChange())
}

// VariablesEditService edits variables in collection and environment files together: one batch
// validates every file before the first write.
type VariablesEditService struct {
	Deps  blockcore.Deps
	Files *apifiles.Store
	Env   *environments.Store
	// Auth gates Unlock; the shared authorizer, so one grace window.
	Auth out.Auth
}

const maxVariableEdits = 500

type VariablesEditArgs struct {
	Edits []environments.VariableEdit `json:"edits"`
}

// Edit edits files in place (comments and key order stay) and seals secrets; a problem file in
// either store writes nothing.
func (s *VariablesEditService) Edit(args VariablesEditArgs) (ApiConfigView, error) {
	if len(args.Edits) == 0 || len(args.Edits) > maxVariableEdits {
		return ApiConfigView{}, ipcerr.Contract("edits: between 1 and %d edits", maxVariableEdits)
	}
	if err := checkVariableEdits(args.Edits); err != nil {
		return ApiConfigView{}, err
	}
	for _, e := range args.Edits {
		if e.Op == environments.OpUnlock {
			return ApiConfigView{}, ipcerr.Contract("unlock goes through Unlock")
		}
	}
	if err := s.commit(args.Edits); err != nil {
		return ApiConfigView{}, apiFilesErr(err)
	}
	return configView(s.Files, s.Env)
}

// commit plans each store's edits first, then writes both.
func (s *VariablesEditService) commit(edits []environments.VariableEdit) error {
	var collection, environment []environments.VariableEdit
	for _, e := range edits {
		switch e.Scope {
		case environments.KindCollection:
			collection = append(collection, e)
		case environments.KindEnvironment:
			environment = append(environment, e)
		default:
			return environments.ErrEditInvalid
		}
	}
	collectionPlan, err := s.Files.PlanVariableEdits(collection)
	if err != nil {
		return err
	}
	environmentPlan, err := s.Env.PlanVariableEdits(environment)
	if err != nil {
		return err
	}
	return environments.CommitPlans(collectionPlan, environmentPlan)
}

func tooBig(v *string) bool {
	return v != nil && (len(*v) > maxApiSecretBytes || strings.ContainsRune(*v, 0))
}

func checkVariableEdits(edits []environments.VariableEdit) error {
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

// Outcomes of Unlock, the vocabulary of every reveal gate.
const (
	UnlockDone                 = "done"
	UnlockCancelled            = "cancelled"
	UnlockConfirmationRequired = "confirmation-required"
)

const unlockReason = "unlock a saved variable value."

// ApiUnlockArgs unlocks secret variables; Confirmed counts only where the OS cannot authenticate.
type ApiUnlockArgs struct {
	Edits     []environments.VariableEdit `json:"edits"`
	Confirmed bool                        `json:"confirmed"`
}

// ApiUnlockResult names the gate's decision; View is set only when Outcome is done.
type ApiUnlockResult struct {
	Outcome string         `json:"outcome"`
	View    *ApiConfigView `json:"view"`
}

// Unlock writes secret values back to files as plain text behind the reveal gate; a declined
// prompt changes nothing.
func (s *VariablesEditService) Unlock(args ApiUnlockArgs) (ApiUnlockResult, error) {
	if len(args.Edits) == 0 || len(args.Edits) > maxVariableEdits {
		return ApiUnlockResult{}, ipcerr.Contract("edits: between 1 and %d edits", maxVariableEdits)
	}
	if err := checkVariableEdits(args.Edits); err != nil {
		return ApiUnlockResult{}, err
	}
	edits := make([]environments.VariableEdit, len(args.Edits))
	for i, e := range args.Edits {
		if e.Op != environments.OpUnlock {
			return ApiUnlockResult{}, ipcerr.Contract("edits: every edit is an unlock")
		}
		// The renderer's flag never reaches the store; only the gate's grant sets it.
		e.Confirmed = true
		edits[i] = e
	}
	outcome, _, err := reveal.Gated(context.Background(), s.Auth, unlockReason, args.Confirmed,
		func() (*string, error) { return nil, nil })
	switch outcome {
	case reveal.AuthError:
		slog.Warn("local authentication errored before unlock", "scope", "apiconfig", "err", err)
		return ApiUnlockResult{}, ipcerr.InternalErr(err)
	case reveal.Cancelled:
		return ApiUnlockResult{Outcome: UnlockCancelled}, nil
	case reveal.ConfirmationRequired:
		return ApiUnlockResult{Outcome: UnlockConfirmationRequired}, nil
	}
	if err := s.commit(edits); err != nil {
		return ApiUnlockResult{}, apiFilesErr(err)
	}
	view, err := configView(s.Files, s.Env)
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

// ApiFileDetail is one file's text and state, whichever store holds it.
type ApiFileDetail struct {
	configfs.FileView
	Kind string `json:"kind"`
}

func isEnvironmentFile(file string) bool { return strings.HasSuffix(file, environments.FileExt) }

func (s *ApiConfigService) File(args ApiFileArgs) (ApiFileDetail, error) {
	if args.File == "" {
		return ApiFileDetail{}, ipcerr.Required("file")
	}
	if isEnvironmentFile(args.File) {
		d, err := s.Env.FileText(args.File)
		if err != nil {
			return ApiFileDetail{}, apiFilesErr(err)
		}
		return ApiFileDetail{FileView: d.FileView, Kind: d.Kind}, nil
	}
	d, err := s.Files.FileText(args.File)
	if err != nil {
		return ApiFileDetail{}, apiFilesErr(err)
	}
	return ApiFileDetail{FileView: d.FileView, Kind: d.Kind}, nil
}

// SaveFile writes the text; invalid text is saved with its problem and the last good content keeps
// serving.
func (s *ApiConfigService) SaveFile(args ApiSaveFileArgs) (ApiFileDetail, error) {
	if args.File == "" {
		return ApiFileDetail{}, ipcerr.Required("file")
	}
	if args.BaseHash == "" {
		return ApiFileDetail{}, ipcerr.Required("baseHash")
	}
	if isEnvironmentFile(args.File) {
		d, err := s.Env.SaveFile(args.File, args.BaseHash, args.Text)
		if err != nil {
			return ApiFileDetail{}, apiFilesErr(err)
		}
		return ApiFileDetail{FileView: d.FileView, Kind: d.Kind}, nil
	}
	d, err := s.Files.SaveFile(args.File, args.BaseHash, args.Text)
	if err != nil {
		return ApiFileDetail{}, apiFilesErr(err)
	}
	return ApiFileDetail{FileView: d.FileView, Kind: d.Kind}, nil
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
	var (
		res configfs.FormResult
		err error
	)
	if isEnvironmentFile(args.File) {
		res = s.Env.Form(args.File, args.Text, args.Edits)
	} else {
		res, err = s.Files.Form(args.File, args.Text, args.Edits)
	}
	if err != nil {
		return configfs.FormResult{}, apiFilesErr(err)
	}
	if len(res.Text) > configfs.MaxFileBytes {
		return configfs.FormResult{}, ipcerr.BadRequest(configfs.ErrTooLarge.Error())
	}
	return res, nil
}
