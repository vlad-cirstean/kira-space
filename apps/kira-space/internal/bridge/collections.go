package bridge

import (
	"encoding/json"
	"errors"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/blockcore"
	"io"
	"path/filepath"
	"strconv"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/apifiles"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/environments"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/postman"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/configfs"
	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/kiraschema"
	"github.com/kirathecat/kira-studio/internal/sqlb"
	"github.com/kirathecat/kira-studio/packages/theme/src/i18n"
)

// CollectionsService guards and translates errors like QueriesService; Go reads and writes the
// file, as renderer chunking of 10-50 MB would take 20-100 round trips.
type CollectionsService struct {
	Deps  blockcore.Deps
	Files *apifiles.Store
	// Env takes imported Postman environments.
	Env *environments.Store
}

// CollectionSummary is a collection row with the environment its requests read: off, active or an
// environment id.
type CollectionSummary struct {
	model.Collection
	Environment string `json:"environment"`
}

// ItemSummary is model.CollectionItem under the name the renderer's mirror uses.
type ItemSummary = model.CollectionItem

type CollectionsTree struct {
	Collections []CollectionSummary `json:"collections"`
	Items       []ItemSummary       `json:"items"`
}

func (s *CollectionsService) List() (CollectionsTree, error) {
	collections, items, err := s.Deps.Repos.Collections.List()
	if err != nil {
		return CollectionsTree{}, ipcerr.InternalErr(err)
	}
	bindings, err := s.Files.Bindings()
	if err != nil {
		return CollectionsTree{}, ipcerr.InternalErr(err)
	}
	out := make([]CollectionSummary, len(collections))
	for i, c := range collections {
		b, ok := bindings[c.ID]
		if !ok {
			b = environments.BindingOff
		}
		out[i] = CollectionSummary{Collection: c, Environment: string(b)}
	}
	return CollectionsTree{Collections: out, Items: items}, nil
}

type CollectionsItemArgs struct {
	ItemID string `json:"itemId"`
}

// readErr maps a read failure: missing is E_NOT_FOUND, a folder or other-protocol item
// E_BAD_REQUEST, anything else (corrupt JSON too) E_INTERNAL.
func readErr[T any](v T, err error) (T, error) {
	var zero T
	switch {
	case err == nil:
		return v, nil
	case errors.Is(err, repos.ErrItemNotFound):
		return zero, ipcerr.NotFound(err.Error())
	case errors.Is(err, repos.ErrNotARequest):
		return zero, ipcerr.BadRequest(err.Error())
	}
	return zero, ipcerr.Internal(err.Error())
}

func (s *CollectionsService) GetRequest(args CollectionsItemArgs) (model.SavedRequest, error) {
	if args.ItemID == "" {
		return model.SavedRequest{}, ipcerr.Required("itemId")
	}
	return readErr(s.Deps.Repos.Collections.GetRequest(args.ItemID))
}

// GetGrpcRequest is GetRequest's gRPC sibling.
func (s *CollectionsService) GetGrpcRequest(args CollectionsItemArgs) (model.SavedGrpcRequest, error) {
	if args.ItemID == "" {
		return model.SavedGrpcRequest{}, ipcerr.Required("itemId")
	}
	return readErr(s.Deps.Repos.Collections.GetGrpcRequest(args.ItemID))
}

type CollectionsSaveRequestArgs struct {
	ItemID  string             `json:"itemId"`
	Name    string             `json:"name"`
	Request model.SavedRequest `json:"request"`
	// Expect and ExpectName are the request and item name the caller last read.
	Expect     *model.SavedRequest `json:"expect,omitempty"`
	ExpectName *string             `json:"expectName,omitempty"`
}

// SaveRequest replaces the request's node in its file and answers with the item row it now projects
// to.
func (s *CollectionsService) SaveRequest(args CollectionsSaveRequestArgs) (ItemSummary, error) {
	if args.ItemID == "" {
		return ItemSummary{}, ipcerr.Required("itemId")
	}
	if args.Name == "" {
		return ItemSummary{}, ipcerr.T(ipcerr.CodeBadRequest, "backend.studio.validation.nameRequired.body", nil)
	}
	if err := args.Request.Validate(); err != nil {
		return ItemSummary{}, ipcerr.BadRequest(err.Error())
	}
	var expect *apifiles.ItemExpect
	if args.Expect != nil || args.ExpectName != nil {
		expect = &apifiles.ItemExpect{Name: args.ExpectName}
		if args.Expect != nil {
			h := apifiles.HTTPOf(*args.Expect)
			expect.HTTP = &h
		}
	}
	if err := s.Files.SaveRequest(args.ItemID, args.Name, apifiles.HTTPOf(args.Request), expect); err != nil {
		return ItemSummary{}, saveItemErr(err)
	}
	return readErr(s.Deps.Repos.Collections.GetItem(args.ItemID))
}

type CollectionsSaveGrpcRequestArgs struct {
	ItemID  string                 `json:"itemId"`
	Name    string                 `json:"name"`
	Request model.SavedGrpcRequest `json:"request"`
	// Expect and ExpectName guard the save like CollectionsSaveRequestArgs.
	Expect     *model.SavedGrpcRequest `json:"expect,omitempty"`
	ExpectName *string                 `json:"expectName,omitempty"`
}

// saveItemErr: a changed item answers E_CONFLICT with details.changed.
func saveItemErr(err error) error {
	if errors.Is(err, apifiles.ErrRequestChanged) {
		e := ipcerr.T(ipcerr.CodeConflict, "backend.studio.collection.requestChanged.body", nil)
		e.Details = json.RawMessage(`{"changed":true}`)
		return e
	}
	return apiFilesErr(err)
}

// SaveGrpcRequest is SaveRequest's gRPC sibling.
func (s *CollectionsService) SaveGrpcRequest(args CollectionsSaveGrpcRequestArgs) (ItemSummary, error) {
	if args.ItemID == "" {
		return ItemSummary{}, ipcerr.Required("itemId")
	}
	if args.Name == "" {
		return ItemSummary{}, ipcerr.T(ipcerr.CodeBadRequest, "backend.studio.validation.nameRequired.body", nil)
	}
	if err := args.Request.Validate(); err != nil {
		return ItemSummary{}, ipcerr.BadRequest(err.Error())
	}
	var expect *apifiles.ItemExpect
	if args.Expect != nil || args.ExpectName != nil {
		expect = &apifiles.ItemExpect{Name: args.ExpectName}
		if args.Expect != nil {
			g := apifiles.GRPCOf(*args.Expect)
			expect.GRPC = &g
		}
	}
	if err := s.Files.SaveGrpcRequest(args.ItemID, args.Name, apifiles.GRPCOf(args.Request), expect); err != nil {
		return ItemSummary{}, saveItemErr(err)
	}
	return readErr(s.Deps.Repos.Collections.GetItem(args.ItemID))
}

type CollectionsCreateCollectionArgs struct {
	Name string `json:"name"`
}

// CreateCollection writes a new empty collection file.
func (s *CollectionsService) CreateCollection(args CollectionsCreateCollectionArgs) (CollectionSummary, error) {
	if args.Name == "" {
		return CollectionSummary{}, ipcerr.T(ipcerr.CodeBadRequest, "backend.studio.validation.nameRequired.body", nil)
	}
	id, err := s.Files.CreateCollection(args.Name)
	if err != nil {
		return CollectionSummary{}, apiFilesErr(err)
	}
	c, err := s.Deps.Repos.Collections.GetCollection(id)
	if err != nil {
		return CollectionSummary{}, ipcerr.InternalErr(err)
	}
	b, err := s.Files.Bindings()
	if err != nil {
		return CollectionSummary{}, ipcerr.InternalErr(err)
	}
	env, ok := b[id]
	if !ok {
		env = environments.BindingOff
	}
	return CollectionSummary{Collection: c, Environment: string(env)}, nil
}

type CollectionsCreateItemArgs struct {
	CollectionID string              `json:"collectionId"`
	ParentID     *string             `json:"parentId"`
	Kind         string              `json:"kind"`
	Name         string              `json:"name"`
	Request      *model.SavedRequest `json:"request"`
}

func (s *CollectionsService) CreateItem(args CollectionsCreateItemArgs) (ItemSummary, error) {
	if args.CollectionID == "" {
		return ItemSummary{}, ipcerr.Required("collectionId")
	}
	if !model.IsCollectionItemKind(args.Kind) {
		return ItemSummary{}, ipcerr.Contract("kind must be 'folder' or 'request'")
	}
	if args.Name == "" {
		return ItemSummary{}, ipcerr.T(ipcerr.CodeBadRequest, "backend.studio.validation.nameRequired.body", nil)
	}
	n := apifiles.NewItem{Name: args.Name, Folder: args.Kind == model.CollectionItemFolder}
	if !n.Folder {
		req := model.SavedRequest{Method: "GET", Headers: []model.SavedHeader{}, BodyMode: "none", CodeLanguage: "json", ParamDescriptions: map[string]string{}}
		if args.Request != nil {
			req = *args.Request
		}
		if err := req.Validate(); err != nil {
			return ItemSummary{}, ipcerr.BadRequest(err.Error())
		}
		h := apifiles.HTTPOf(req)
		n.HTTP = &h
	}
	return s.createItem(args.CollectionID, args.ParentID, n)
}

type CollectionsCreateGrpcItemArgs struct {
	CollectionID string                  `json:"collectionId"`
	ParentID     *string                 `json:"parentId"`
	Name         string                  `json:"name"`
	Request      *model.SavedGrpcRequest `json:"request"`
}

func (s *CollectionsService) CreateGrpcItem(args CollectionsCreateGrpcItemArgs) (ItemSummary, error) {
	if args.CollectionID == "" {
		return ItemSummary{}, ipcerr.Required("collectionId")
	}
	if args.Name == "" {
		return ItemSummary{}, ipcerr.T(ipcerr.CodeBadRequest, "backend.studio.validation.nameRequired.body", nil)
	}
	req := model.SavedGrpcRequest{TLSMode: "tls", DescriptorMode: "reflection", ImportPaths: []string{}, Metadata: []model.SavedGrpcMetaRow{}}
	if args.Request != nil {
		req = *args.Request
	}
	if err := req.Validate(); err != nil {
		return ItemSummary{}, ipcerr.BadRequest(err.Error())
	}
	g := apifiles.GRPCOf(req)
	return s.createItem(args.CollectionID, args.ParentID, apifiles.NewItem{Name: args.Name, GRPC: &g})
}

func (s *CollectionsService) createItem(collectionID string, parentID *string, n apifiles.NewItem) (ItemSummary, error) {
	parent := ""
	if parentID != nil {
		parent = *parentID
	}
	id, err := s.Files.CreateItem(collectionID, parent, n)
	if err != nil {
		return ItemSummary{}, apiFilesErr(err)
	}
	return readErr(s.Deps.Repos.Collections.GetItem(id))
}

// CollectionsTargetArgs names a 'collection' or 'item' row, so the renderer need not know which
// table a tree row lives in.
type CollectionsTargetArgs struct {
	ID     string `json:"id"`
	Target string `json:"target"`
	Name   string `json:"name,omitempty"`
}

func (s *CollectionsService) Rename(args CollectionsTargetArgs) error {
	if args.ID == "" {
		return ipcerr.Required("id")
	}
	if args.Target != "collection" && args.Target != "item" {
		return ipcerr.Contract("target must be 'collection' or 'item'")
	}
	if args.Name == "" {
		return ipcerr.T(ipcerr.CodeBadRequest, "backend.studio.validation.nameRequired.body", nil)
	}
	var err error
	if args.Target == "collection" {
		err = s.Files.RenameCollection(args.ID, args.Name)
	} else {
		err = s.Files.RenameItem(args.ID, args.Name)
	}
	return apiFilesErr(err)
}

type CollectionsSetEnvironmentArgs struct {
	CollectionID string `json:"collectionId"`
	// Binding is off, active or an environment id.
	Binding string `json:"binding"`
}

// SetEnvironment binds the collection's requests to an environment: off, active or one id.
func (s *CollectionsService) SetEnvironment(args CollectionsSetEnvironmentArgs) error {
	if args.CollectionID == "" {
		return ipcerr.Required("collectionId")
	}
	binding, err := environments.ParseBinding(args.Binding)
	if err != nil {
		return ipcerr.Contract("%s", err.Error())
	}
	return apiFilesErr(s.Files.SetCollectionEnvironment(args.CollectionID, binding))
}

type CollectionsDeleteManyArgs struct {
	CollectionIDs []string `json:"collectionIds"`
	ItemIDs       []string `json:"itemIds"`
}

// DeleteMany deletes collection files and items, each with its subtree.
func (s *CollectionsService) DeleteMany(args CollectionsDeleteManyArgs) error {
	if len(args.CollectionIDs) == 0 && len(args.ItemIDs) == 0 {
		return ipcerr.Required("collectionIds or itemIds")
	}
	return apiFilesErr(s.Files.DeleteItems(args.CollectionIDs, args.ItemIDs))
}

type CollectionsMoveItemsArgs struct {
	ItemIDs      []string `json:"itemIds"`
	CollectionID string   `json:"collectionId"`
	ParentID     *string  `json:"parentId"`
	BeforeID     *string  `json:"beforeId"`
}

// MoveItems moves requests and folders with subtrees under parentId (null is the root) before
// beforeId (null is last).
func (s *CollectionsService) MoveItems(args CollectionsMoveItemsArgs) (map[string]string, error) {
	if len(args.ItemIDs) == 0 {
		return nil, ipcerr.Required("itemIds")
	}
	if args.CollectionID == "" {
		return nil, ipcerr.Required("collectionId")
	}
	moved, err := s.Files.MoveItems(args.ItemIDs, args.CollectionID, args.ParentID, args.BeforeID)
	if err != nil {
		return nil, apiFilesErr(err)
	}
	return moved, nil
}

type CollectionsReorderCollectionsArgs struct {
	IDs []string `json:"ids"`
}

func (s *CollectionsService) ReorderCollections(args CollectionsReorderCollectionsArgs) error {
	if len(args.IDs) == 0 {
		return ipcerr.Required("ids")
	}
	if err := s.Files.ReorderCollections(args.IDs); err != nil {
		return apiFilesErr(err)
	}
	return nil
}

// apiFilesErr maps a write failure: missing row or item is E_NOT_FOUND, a broken or refused file
// E_BAD_REQUEST, a file changed twice E_CONFLICT.
func apiFilesErr(err error) error {
	var broken *apifiles.BrokenError
	var invalid *apifiles.InvalidError
	switch {
	case errors.As(err, &broken):
		return ipcerr.T(ipcerr.CodeBadRequest, "backend.studio.apiFiles.fileBroken.body",
			map[string]string{"line": strconv.Itoa(broken.Line)})
	case errors.As(err, &invalid):
		return ipcerr.BadRequest(invalid.Problem.Message)
	case errors.Is(err, apifiles.ErrNotFound), errors.Is(err, apifiles.ErrItemGone), errors.Is(err, environments.ErrNotFound), errors.Is(err, environments.ErrVariableGone):
		return ipcerr.T(ipcerr.CodeNotFound, "backend.studio.apiFiles.notFound.body", nil)
	case errors.Is(err, apifiles.ErrInvalidMove):
		return ipcerr.T(ipcerr.CodeBadRequest, "backend.studio.collection.invalidMove.body", nil)
	case errors.Is(err, apifiles.ErrInvalidOrder), errors.Is(err, environments.ErrInvalidOrder):
		return ipcerr.T(ipcerr.CodeBadRequest, "backend.studio.collection.invalidOrder.body", nil)
	case errors.Is(err, apifiles.ErrNotFolder), errors.Is(err, apifiles.ErrProtocol), errors.Is(err, configfs.ErrInvalid),
		errors.Is(err, environments.ErrVariableKind), errors.Is(err, environments.ErrUnconfirmed), errors.Is(err, environments.ErrEditInvalid):
		return ipcerr.BadRequest(err.Error())
	case errors.Is(err, configfs.ErrConflict):
		return ipcerr.T(ipcerr.CodeConflict, "backend.studio.apiFiles.changed.body", nil)
	case errors.Is(err, environments.ErrSecretStoreOff):
		return ipcerr.T(ipcerr.CodeSecretStore, "backend.studio.apiFiles.noStore.body", nil)
	}
	return ipcerr.Wrap(err)
}

type ImportWarning struct {
	Kind   string `json:"kind"`
	Count  int    `json:"count"`
	Detail string `json:"detail"`
}

// ImportReport is what Import answers with.
type ImportReport struct {
	CollectionID string `json:"collectionId"`
	Name         string `json:"name"`
	Folders      int    `json:"folders"`
	Requests     int    `json:"requests"`
	// SecretsUnset names the secret variables that arrived with no value: a collection import seals
	// none.
	SecretsUnset []string        `json:"secretsUnset"`
	Warnings     []ImportWarning `json:"warnings"`
}

// importWarningKinds fixes the order warnings are reported in.
var importWarningKinds = []string{
	postman.WarnScriptsInert, postman.WarnAuthInert, postman.WarnVariablesInert, postman.WarnVariablesImported,
	postman.WarnEmptyValues, postman.WarnDisabledVariables, postman.WarnUnnamedVariables,
	postman.WarnGraphQLBody, postman.WarnUnsupportedMethod, postman.WarnUnresolvedFile,
	postman.WarnInlineFileContent, postman.WarnDisabledBody, postman.WarnMissingRequest, postman.WarnMalformedItem,
}

func importWarningDetail(kind string, n int) string {
	c := strconv.Itoa(n)
	switch kind {
	case postman.WarnScriptsInert:
		return i18n.T("backend.studio.collection.import.scriptsInert.body", map[string]string{"count": c})
	case postman.WarnAuthInert:
		return i18n.T("backend.studio.collection.import.authInert.body", map[string]string{"count": c})
	case postman.WarnVariablesInert:
		return i18n.T("backend.studio.collection.import.variablesInert.body", map[string]string{"count": c})
	case postman.WarnVariablesImported:
		return i18n.T("backend.studio.collection.import.variablesImported.body", map[string]string{"count": c})
	case postman.WarnGraphQLBody:
		return i18n.T("backend.studio.collection.import.graphqlBody.body", map[string]string{"count": c, "format": "GraphQL"})
	case postman.WarnUnsupportedMethod:
		return i18n.T("backend.studio.collection.import.unsupportedMethod.body", map[string]string{"count": c, "method": "GET"})
	case postman.WarnUnresolvedFile:
		return i18n.T("backend.studio.collection.import.unresolvedFile.body", map[string]string{"count": c})
	case postman.WarnInlineFileContent:
		return i18n.T("backend.studio.collection.import.inlineFileContent.body", map[string]string{"count": c})
	case postman.WarnDisabledBody:
		return i18n.T("backend.studio.collection.import.disabledBody.body", map[string]string{"count": c})
	case postman.WarnMalformedItem:
		return i18n.T("backend.studio.collection.import.malformedItem.body", map[string]string{"count": c})
	case postman.WarnEmptyValues:
		return i18n.T("backend.studio.collection.import.emptyValues.body", map[string]string{"count": c})
	case postman.WarnDisabledVariables:
		return i18n.T("backend.studio.collection.import.disabledVariables.body", map[string]string{"count": c})
	case postman.WarnUnnamedVariables:
		return i18n.T("backend.studio.collection.import.unnamedVariables.body", map[string]string{"count": c})
	case postman.WarnMissingRequest:
		return i18n.T("backend.studio.collection.import.missingRequest.body", map[string]string{"count": c})
	}
	return ""
}

type CollectionsImportArgs struct {
	Paths []string `json:"paths"`
}

// EnvironmentImportReport is what one imported environment file answers with.
type EnvironmentImportReport struct {
	EnvironmentID string `json:"environmentId"`
	Name          string `json:"name"`
	Variables     int    `json:"variables"`
	// SecretsUnset names the secret variables that arrived with no value.
	SecretsUnset []string        `json:"secretsUnset"`
	Warnings     []ImportWarning `json:"warnings"`
}

// (Error says why).
type ImportFileResult struct {
	Path        string                   `json:"path"`
	FileName    string                   `json:"fileName"`
	Kind        string                   `json:"kind"`
	Collection  *ImportReport            `json:"collection"`
	Environment *EnvironmentImportReport `json:"environment"`
	Error       *string                  `json:"error"`
}

// ImportResult lists one entry per path, in the order given.
type ImportResult struct {
	Files []ImportFileResult `json:"files"`
}

// Import parses and writes each file: a collection in one transaction, an environment as one row;
// only paths cross the bridge.
func (s *CollectionsService) Import(args CollectionsImportArgs) (ImportResult, error) {
	if len(args.Paths) == 0 {
		return ImportResult{}, ipcerr.Required("paths")
	}
	result := ImportResult{Files: make([]ImportFileResult, 0, len(args.Paths))}
	var changes []ApiDataChange
	treeChanged, envsChanged := false, false
	for _, path := range args.Paths {
		entry := ImportFileResult{Path: path, FileName: filepath.Base(path)}
		file, err := s.importFile(path)
		switch {
		case err != nil:
			msg := importErrorMessage(err)
			entry.Error = &msg
		case file.collection != nil:
			entry.Kind, entry.Collection = "collection", file.collection
		default:
			entry.Kind, entry.Environment = "environment", file.environment
		}
		treeChanged = treeChanged || file.treeCommitted
		envsChanged = envsChanged || file.environment != nil
		result.Files = append(result.Files, entry)
	}
	if treeChanged {
		changes = append(changes, treeChange())
	}
	if len(changes) > 0 {
		emitApiData(s.Deps.Out.Events, changes...)
	}
	if envsChanged {
		emitEnvironments(s.Deps.Out.Events, environmentsChange())
	}
	return result, nil
}

func importErrorMessage(err error) string {
	var coded *ipcerr.Error
	if errors.As(err, &coded) {
		return coded.Message
	}
	return err.Error()
}

// importedFile is what importFile wrote; treeCommitted stays true when a collection committed and a
// later step failed, so other windows see the partial state.
type importedFile struct {
	collection    *ImportReport
	environment   *EnvironmentImportReport
	treeCommitted bool
}

func (s *CollectionsService) importFile(path string) (importedFile, error) {
	f, _, err := fileservice.Host().Open(path)
	if err != nil {
		return importedFile{}, ipcerr.T(ipcerr.CodeBadRequest, "backend.studio.file.readFailed.error",
			map[string]string{"path": path, "detail": err.Error()})
	}
	defer f.Close()

	parsed, err := postman.ParseFile(f)
	if err != nil {
		// A refusal here concerns the file's own content (version gate, non-Postman JSON), the
		// user's to fix, not an internal failure.
		return importedFile{}, ipcerr.BadRequest(err.Error())
	}
	if parsed.Environment != nil {
		report, err := s.importEnvironment(parsed.Environment)
		return importedFile{environment: report}, err
	}
	return s.importCollection(parsed.Collection)
}

func (s *CollectionsService) importEnvironment(env *postman.Environment) (*EnvironmentImportReport, error) {
	stem, err := s.Env.ImportPostman(env)
	if err != nil {
		return nil, apiFilesErr(err)
	}
	var id string
	c := kiraschema.Environments
	sel := sqlb.SQLite.Select(c.ID).From(c.Table)
	sel.Where(sel.Equal(c.Stem, stem))
	if err := sqlb.QueryRow(s.Deps.DB, sel).Scan(&id); err != nil {
		return nil, ipcerr.InternalErr(err)
	}
	report := &EnvironmentImportReport{
		EnvironmentID: id, Name: env.Name, Variables: len(env.Variables),
		SecretsUnset: []string{}, Warnings: []ImportWarning{},
	}
	if unset, err := s.Env.UnsetSecrets(stem + environments.FileExt); err == nil {
		report.SecretsUnset = unset
	}
	for _, w := range []struct {
		kind  string
		count int
	}{
		{postman.WarnDisabledVariables, env.Disabled},
		{postman.WarnEmptyValues, env.Empty},
		{postman.WarnUnnamedVariables, env.Unnamed},
	} {
		if w.count > 0 {
			report.Warnings = append(report.Warnings, ImportWarning{
				Kind: w.kind, Count: w.count, Detail: importWarningDetail(w.kind, w.count),
			})
		}
	}
	return report, nil
}

func (s *CollectionsService) importCollection(tree *postman.Tree) (importedFile, error) {
	stem, err := s.Files.ImportCollection(tree)
	if err != nil {
		return importedFile{}, apiFilesErr(err)
	}
	out := importedFile{treeCommitted: true}
	var id, name string
	c := kiraschema.APICollections
	sel := sqlb.SQLite.Select(c.ID, c.Name).From(c.Table)
	sel.Where(sel.Equal(c.Stem, stem))
	if err := sqlb.QueryRow(s.Deps.DB, sel).Scan(&id, &name); err != nil {
		return out, ipcerr.InternalErr(err)
	}
	report := &ImportReport{
		CollectionID: id, Name: name,
		Folders: tree.Report.Folders, Requests: tree.Report.Requests,
		SecretsUnset: []string{}, Warnings: []ImportWarning{},
	}
	if unset, err := s.Files.UnsetSecrets(stem + apifiles.CollectionExt); err == nil {
		report.SecretsUnset = unset
	}
	for _, kind := range importWarningKinds {
		count := tree.Report.Warnings[kind]
		if count == 0 {
			continue
		}
		report.Warnings = append(report.Warnings, ImportWarning{
			Kind: kind, Count: count, Detail: importWarningDetail(kind, count),
		})
	}
	out.collection = report
	return out, nil
}

type CollectionsExportArgs struct {
	CollectionID string `json:"collectionId"`
	Path         string `json:"path"`
}

// writeExportFile writes atomically beside the target and renames only on full success, so a failed
// re-export never destroys a good file.
func writeExportFile(path string, write func(io.Writer) error) error {
	p, err := fileservice.Host().Create(path, fileservice.WriteOptions{Perm: 0o600, KeepPerm: true})
	if err != nil {
		return ipcerr.T(ipcerr.CodeBadRequest, "backend.studio.collection.writeFailed.error",
			map[string]string{"path": path, "detail": err.Error()})
	}
	defer func() { _ = p.Discard() }()

	if err := write(p); err != nil {
		return ipcerr.InternalErr(err)
	}
	if _, err := p.Commit(); err != nil {
		return ipcerr.T(ipcerr.CodeInternal, "backend.studio.collection.finishWriteFailed.error",
			map[string]string{"path": path, "detail": err.Error()})
	}
	return nil
}

// ExportReport: secrets are written valueless (SecretCount); SkippedGrpc counts gRPC items Postman
// v2.1 cannot represent, as silent skipping breaks the round trip.
type ExportReport struct {
	SecretCount int `json:"secretCount"`
	SkippedGrpc int `json:"skippedGrpc"`
}

// Export writes the collection at path as Collection v2.1 JSON.
func (s *CollectionsService) Export(args CollectionsExportArgs) (ExportReport, error) {
	if args.CollectionID == "" {
		return ExportReport{}, ipcerr.Required("collectionId")
	}
	if args.Path == "" {
		return ExportReport{}, ipcerr.Required("path")
	}
	tree, err := s.Deps.Repos.Collections.LoadTree(args.CollectionID)
	if err != nil {
		return ExportReport{}, ipcerr.InternalErr(err)
	}

	if err := writeExportFile(args.Path, func(w io.Writer) error { return postman.Write(w, tree) }); err != nil {
		return ExportReport{}, err
	}

	secretCount := 0
	for _, v := range tree.Variables {
		if v.Secret {
			secretCount++
		}
	}
	skippedGrpc := 0
	for _, item := range tree.Items {
		if item.Protocol == "grpc" {
			skippedGrpc++
		}
	}
	return ExportReport{SecretCount: secretCount, SkippedGrpc: skippedGrpc}, nil
}
