package ipcfixture

import (
	"context"
	"os"
	"sync"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapterhost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appcore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/connections"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/connfiles"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/enginecache"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/maskrules"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/preconnect"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/tree"
	"github.com/kirathecat/kira-studio/internal/configfs"
	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/internal/secrets"
)

// cacheBudgetBytes is large enough that no scenario evicts; the number is not under test.
const cacheBudgetBytes = 64 << 20

// App wires the real stack a fixture generator needs: migrated storage, cipher, connections and
// tree services over a real dispatcher, and bridge services.
type App struct {
	Repos       *repos.Repos
	Files       *connfiles.Loader
	Cipher      *secrets.Cipher
	Connections *connections.Service
	Tree        *tree.Service
	Router      *adapterhost.Router
	Dispatcher  *adapterhost.Dispatcher

	ConnectionsSvc *bridge.ConnectionsService
	TreeSvc        *bridge.TreeService
	MaskRulesSvc   *bridge.MaskRulesService

	connectedMu  sync.Mutex
	connectedIDs []string

	nextID string
}

func (a *App) mintID() string {
	if a.nextID != "" {
		id := a.nextID
		a.nextID = ""
		return id
	}
	return ids.NewID()
}

func (a *App) trackConnected(id string) {
	a.connectedMu.Lock()
	defer a.connectedMu.Unlock()
	a.connectedIDs = append(a.connectedIDs, id)
}

func (a *App) disconnectTracked() {
	a.connectedMu.Lock()
	ids := append([]string(nil), a.connectedIDs...)
	a.connectedMu.Unlock()
	for _, id := range ids {
		_ = a.Router.Disconnect(context.Background(), id)
	}
}

// NewApp builds one App per test in a fresh Space home; cleanup runs in reverse of main.go's
// teardown.
func NewApp(t *testing.T) *App {
	t.Helper()
	t.Setenv("KIRA_SPACE_HOME", t.TempDir())
	// Required on Linux (no Keychain); every scenario needs a cipher to store a password.
	t.Setenv("KIRA_INSECURE_SECRETS", "1")

	db, err := storage.Open()
	if err != nil {
		t.Fatalf("ipcfixture: storage.Open: %v", err)
	}
	t.Cleanup(func() { _ = db.Close() })

	r, err := repos.New(db.DB)
	if err != nil {
		t.Fatalf("ipcfixture: repos.New: %v", err)
	}
	t.Cleanup(func() { _ = r.Close() })

	cipher := secrets.New()
	if !cipher.Status().Available {
		t.Fatalf("ipcfixture: cipher unavailable: %+v", cipher.Status())
	}

	deps := adapters.Deps{Log: func(level, message string) {}}
	cache := enginecache.NewCache(cacheBudgetBytes, deps.Log)
	router := adapterhost.NewRouter(deps, cache)
	dispatcher := adapterhost.NewDispatcher(router.Host(), cache)

	app := &App{Repos: r, Cipher: cipher, Router: router, Dispatcher: dispatcher}
	var connectionsSvc *connections.Service
	var maskRulesSvc *maskrules.Service
	files, err := connfiles.New(connfiles.Options{
		DB: db.DB, Dir: configfs.ModuleDir(os.Getenv("KIRA_SPACE_HOME"), connfiles.Folder),
		Secrets: &connfiles.Secrets{Store: secrets.NewStore(db.DB, cipher), DB: db.DB},
		NewID:   app.mintID,
		OnChange: func(ch connfiles.Changes) {
			connectionsSvc.ConfigChanged(ch)
			bridge.EmitConnectionChanges(discardEmitter{}, maskRulesSvc, nil, ch)
		},
		OnForget: func(id string) { connectionsSvc.Removed(id) },
	})
	if err != nil {
		t.Fatalf("ipcfixture: connfiles.New: %v", err)
	}
	t.Cleanup(files.Close)

	pre := preconnect.New()
	connectionsSvc = connections.New(connections.Deps{
		Conns: r.Connections, Files: files, Metadata: r.Metadata, Backend: router, Preconnect: pre,
	})
	connectionsSvc.Start()
	t.Cleanup(connectionsSvc.Shutdown)

	treeSvc := tree.New(r.Connections, r.Metadata, router, connectionsSvc)

	// The correlation key needs a Cipher, constructed separately.
	maskKeysRepo := repos.NewMaskKeys(db.DB, cipher)
	maskRulesSvc = maskrules.New(r.MaskRules, maskKeysRepo, files)

	appDeps := appcore.Deps{
		DB: db.DB, Repos: r, Connections: connectionsSvc, ConnectionFiles: files, Tree: treeSvc, Router: router,
		MaskRules: maskRulesSvc,
	}

	app.Files, app.Connections, app.Tree = files, connectionsSvc, treeSvc
	app.ConnectionsSvc = &bridge.ConnectionsService{Deps: appDeps}
	app.TreeSvc = &bridge.TreeService{Deps: appDeps}
	app.MaskRulesSvc = &bridge.MaskRulesService{Deps: appDeps}
	// Every test connects through Recorder.ConnectionsConnect and none disconnects: adapters would
	// pile up in adapters.live after the DB is gone.
	t.Cleanup(app.disconnectTracked)
	return app
}

// SeedConnection writes a connection file through the real loader with the fixed id committed
// fixtures carry, and seals its password and URI.
func (a *App) SeedConnection(t *testing.T, id string, fields model.ConnectionFields, password *string) model.ConnectionSummary {
	t.Helper()
	stem := a.Files.FreeStem(connfiles.Slug(fields.Name))
	file := connfiles.FileOf(fields, nil, model.EmptyVisibility(), "", "", "")
	if fields.URI != nil {
		name := stem + ".uri"
		if err := a.Files.PutSecret(connfiles.KindURI, name, *fields.URI); err != nil {
			t.Fatalf("ipcfixture: seal uri %s: %v", id, err)
		}
		file.URI = connfiles.RefOf(name)
	}
	if password != nil {
		name := stem + ".password"
		if err := a.Files.PutSecret(connfiles.KindPassword, name, *password); err != nil {
			t.Fatalf("ipcfixture: seed secret %s: %v", id, err)
		}
		file.Password = connfiles.RefOf(name)
	}
	a.nextID = id
	if _, err := a.Files.CreateAt(stem, file); err != nil {
		t.Fatalf("ipcfixture: seed connection %s: %v", id, err)
	}
	created, err := a.Repos.Connections.Get(id)
	if err != nil || created == nil {
		t.Fatalf("ipcfixture: seeded connection %s unreadable: %v", id, err)
	}
	return *created
}

type discardEmitter struct{}

func (discardEmitter) Emit(string, any)           {}
func (discardEmitter) EmitTo(string, string, any) {}
func (discardEmitter) EmitFocused(string, any)    {}

type Recorder struct {
	App     *App
	Control []ControlSnapshot
	Port    []PortSnapshot
}

func NewRecorder(app *App) *Recorder { return &Recorder{App: app} }

func (r *Recorder) recordControl(channel string, args, response any) {
	r.Control = append(r.Control, ControlSnapshot{Channel: channel, Args: rawJSON(args), Response: rawJSON(response)})
}

func (r *Recorder) recordPort(op string, payload, response any, delayMs *int) {
	r.Port = append(r.Port, PortSnapshot{Op: op, Payload: rawJSON(payload), Response: rawJSON(response), DelayMs: delayMs})
}

// OverrideLastControlResponse replaces the last ControlSnapshot's Response where the real answer
// holds a value the fixture freezes (e.g. mysql row estimate).
func (r *Recorder) OverrideLastControlResponse(response any) {
	r.Control[len(r.Control)-1].Response = rawJSON(response)
}

func (r *Recorder) ConnectionsList(t *testing.T) []model.ConnectionSummary {
	t.Helper()
	list, err := r.App.ConnectionsSvc.List()
	if err != nil {
		t.Fatalf("ipcfixture: connections list: %v", err)
	}
	frozen := make([]FrozenConnectionSummary, len(list))
	for i, s := range list {
		frozen[i] = FreezeConnectionSummary(s)
	}
	r.recordControl(channelConnectionsList, nil, frozen)
	return list
}

func (r *Recorder) ConnectionsStates(t *testing.T) []model.ConnectionState {
	t.Helper()
	states, err := r.App.ConnectionsSvc.States()
	if err != nil {
		t.Fatalf("ipcfixture: connections states: %v", err)
	}
	if states == nil {
		states = []model.ConnectionState{}
	}
	r.recordControl(channelConnectionsStates, nil, states)
	return states
}

func (r *Recorder) ConnectionsConnect(t *testing.T, id string) model.ConnectionState {
	t.Helper()
	state, err := r.App.ConnectionsSvc.Connect(bridge.ConnectionsIDArgs{ID: id})
	if err != nil {
		t.Fatalf("ipcfixture: connect %s: %v", id, err)
	}
	if state.Status != "connected" {
		msg := ""
		if state.Error != nil {
			msg = *state.Error
		}
		t.Fatalf("ipcfixture: connect %s: status=%s error=%s", id, state.Status, msg)
	}
	r.App.trackConnected(id) // NewApp's t.Cleanup disconnects this automatically.
	r.recordControl(channelConnectionsConnect, bridge.ConnectionsIDArgs{ID: id}, FreezeConnectionState(state))
	return state
}

func (r *Recorder) TreeChildren(t *testing.T, connectionID, path string, refresh bool) tree.ChildrenResult {
	t.Helper()
	args := bridge.TreeChildrenArgs{ConnectionID: connectionID, Path: path, Refresh: refresh}
	result, err := r.App.TreeSvc.Children(args)
	if err != nil {
		t.Fatalf("ipcfixture: tree children %s %q: %v", connectionID, path, err)
	}
	if result.Nodes == nil {
		result.Nodes = []model.TreeNode{}
	}
	r.recordControl(channelTreeChildren, args, result)
	return result
}

func (r *Recorder) TreeDescribe(t *testing.T, connectionID, path string, refresh bool, tabID *string) tree.DescribeResult {
	t.Helper()
	args := bridge.TreeDescribeArgs{ConnectionID: connectionID, Path: path, Refresh: refresh, TabID: tabID}
	result, err := r.App.TreeSvc.Describe(args)
	if err != nil {
		t.Fatalf("ipcfixture: tree describe %s %q: %v", connectionID, path, err)
	}
	r.recordControl(channelTreeDescribe, args, result)
	return result
}

func (r *Recorder) TreeDefinition(t *testing.T, connectionID, path string, refresh bool, tabID *string) tree.DefinitionResult {
	t.Helper()
	args := bridge.TreeDescribeArgs{ConnectionID: connectionID, Path: path, Refresh: refresh, TabID: tabID}
	result, err := r.App.TreeSvc.Definition(args)
	if err != nil {
		t.Fatalf("ipcfixture: tree definition %s %q: %v", connectionID, path, err)
	}
	r.recordControl(channelTreeDefinition, args, result)
	return result
}

// OpsCancel matches committed fixtures: no args, no response; kept so a regenerated fixture does
// not diff.
func (r *Recorder) OpsCancel(t *testing.T, opID string) bool {
	t.Helper()
	cancelled, err := r.App.Router.Cancel(context.Background(), WireOpID(opID))
	if err != nil {
		t.Fatalf("ipcfixture: cancel %s: %v", opID, err)
	}
	r.recordControl(channelOpsCancel, nil, nil)
	return cancelled
}

func (r *Recorder) DataRead(t *testing.T, req adapterhost.ReadRequestWire, delayMs *int) adapterhost.ReadResponse {
	t.Helper()
	resp, err := r.App.Dispatcher.Read(context.Background(), WireRead(req))
	if err != nil {
		t.Fatalf("ipcfixture: data read %s: %v", req.OpID, err)
	}
	logical, err := DecodePage(resp.Page)
	if err != nil {
		t.Fatalf("ipcfixture: decode page for %s: %v", req.OpID, err)
	}
	response := struct {
		Kind   string `json:"kind"`
		Page   any    `json:"page"`
		Source string `json:"source"`
	}{Kind: "read", Page: logical, Source: resp.Source}
	r.recordPort(dataOpRead, req, response, delayMs)
	return resp
}

func (r *Recorder) DataCount(t *testing.T, req adapterhost.CountRequestWire) adapterhost.CountResponse {
	t.Helper()
	resp, err := r.App.Dispatcher.Count(context.Background(), WireCount(req))
	if err != nil {
		t.Fatalf("ipcfixture: data count %s: %v", req.OpID, err)
	}
	response := struct {
		Kind   string `json:"kind"`
		Value  int64  `json:"value"`
		Exact  bool   `json:"exact"`
		Stale  bool   `json:"stale"`
		Source string `json:"source"`
	}{Kind: "count", Value: resp.Value, Exact: resp.Exact, Stale: false, Source: resp.Source}
	r.recordPort(dataOpCount, req, response, nil)
	return resp
}

func (r *Recorder) DataExecute(t *testing.T, req adapterhost.ExecuteRequestWire) adapterhost.ExecuteResponse {
	t.Helper()
	resp, err := r.App.Dispatcher.Execute(context.Background(), WireExecute(req))
	if err != nil {
		t.Fatalf("ipcfixture: data execute %s: %v", req.OpID, err)
	}
	logicalPages := make([]any, len(resp.Pages))
	for i, p := range resp.Pages {
		logical, err := DecodePage(p)
		if err != nil {
			t.Fatalf("ipcfixture: decode page %d for %s: %v", i, req.OpID, err)
		}
		logicalPages[i] = logical
	}
	response := struct {
		Kind  string `json:"kind"`
		Pages []any  `json:"pages"`
	}{Kind: "execute", Pages: logicalPages}
	r.recordPort(dataOpExecute, req, response, nil)
	return resp
}

func (r *Recorder) DataMutate(t *testing.T, req adapterhost.MutateRequestWire) adapterhost.MutateResponse {
	t.Helper()
	resp, err := r.App.Dispatcher.Mutate(context.Background(), WireMutate(req))
	if err != nil {
		t.Fatalf("ipcfixture: data mutate %s: %v", req.OpID, err)
	}
	response := struct {
		Kind         string `json:"kind"`
		AffectedRows int    `json:"affectedRows"`
	}{Kind: "mutate", AffectedRows: resp.AffectedRows}
	r.recordPort(dataOpMutate, req, response, nil)
	return resp
}

func (r *Recorder) DataInvalidate(t *testing.T, req adapterhost.InvalidateRequestWire) {
	t.Helper()
	r.App.Dispatcher.Invalidate(req)
	payload := struct {
		ConnectionID string `json:"connectionId"`
		Path         string `json:"path"`
		Scope        string `json:"scope,omitempty"`
	}{ConnectionID: req.ConnectionID, Path: req.Path, Scope: req.Scope}
	response := struct {
		Kind string `json:"kind"`
	}{Kind: "invalidate"}
	r.recordPort(dataOpInvalidate, payload, response, nil)
}
