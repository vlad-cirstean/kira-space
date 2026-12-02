package dbmcpflow

import (
	"encoding/hex"
	"encoding/json"
	"fmt"
	"net/http"
	"net/url"
	"regexp"
	"strings"
	"testing"
	"time"

	"github.com/modelcontextprotocol/go-sdk/mcp"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/dbmcp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execrules"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/servers"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/keptvars"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/approvals"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// opRow waits for the finished op row of kind whose command is command.
func (f *fixture) scriptOpRow(t *testing.T, kind, command string) oplog.Record {
	t.Helper()
	var row oplog.Record
	testx.WaitUntil(t, 10*time.Second, func() bool {
		recent, err := f.app.W.Ops.Recent(bridge.OpsRecentArgs{Limit: 100})
		if err != nil {
			t.Fatal(err)
		}
		for _, r := range recent {
			if r.Kind == kind && r.Status != "running" && r.Command != nil && *r.Command == command {
				row = r
				return true
			}
		}
		return false
	})
	return row
}

func (f *fixture) writeDev(t *testing.T, hosts string, autoReads bool) {
	t.Helper()
	text := "name: Dev\ncolor: green\nagentAutoApproveReads: " + fmt.Sprint(autoReads) + "\nvariables:\n" +
		"  - name: base_url\n    value: BASE\n    agent: true\n" +
		"  - name: token\n    secret: ${secret:dev.token}\n    agent: true\n    agentHosts: [" + hosts + "]\n" +
		"  - name: other\n    secret: ${secret:dev.other}\n"
	f.app.WriteAPIFile(t, devFile, []byte(strings.Replace(text, "BASE", f.base, 1)))
}

var expiresIn = regexp.MustCompile(`"expiresInSeconds":\d+`)

func keepNames(keep []bridge.DbMcpPendingKeep) []string {
	var names []string
	for _, k := range keep {
		names = append(names, k.Name)
	}
	return names
}

// stableHeld masks the held text and raw response, whose timing digits vary.
func stableHeld(h bridge.DbMcpPendingResponse) bridge.DbMcpPendingResponse {
	h.Text, h.Raw = stable(h.Text), stable(h.Raw)
	return h
}

// startHeldFromQueue waits for the oldest response item and returns it with its held response.
func (f *fixture) startHeldFromQueue(t *testing.T) heldCall {
	t.Helper()
	testx.WaitUntil(t, 10*time.Second, func() bool { return f.stageNow(t) == "response" })
	req := f.pending(t)
	return heldCall{req: req, held: f.pendingResponse(t, req.RequestID)}
}

// answerWith answers one item with options, failing on a refusal.
func (f *fixture) answerWith(t *testing.T, approve bool, id string, opts map[string]string) {
	t.Helper()
	args := approvals.AnswerArgs{IDs: []string{id}, Approve: approve}
	if len(opts) > 0 {
		args.Options = map[string]json.RawMessage{}
		for k, v := range opts {
			args.Options[k] = json.RawMessage(v)
		}
	}
	res, err := f.app.W.ApprovalsSvc.Answer(args)
	if err != nil {
		t.Fatal(err)
	}
	for _, r := range res {
		if r.Error != "" {
			t.Fatalf("answer %s: %+v", r.ID, r)
		}
	}
}

// heldCall is an api_request whose response waits for the user's review.
type heldCall struct {
	pending chan callOutcome
	req     pendingReq
	held    bridge.DbMcpPendingResponse
}

// Helpers of the API side e2e scenarios (P686 Stream A).

// e2eOpts is the normalisation every API scenario contract shares: volatile fields masked and the test
// server's address replaced.
func (f *fixture) e2eOpts(srvURL string, extra ...flowharness.ContractOption) []flowharness.ContractOption {
	opts := []flowharness.ContractOption{
		flowharness.Mask("createdAt", "expiresAt", "cwd", "environment.id", "expiresInSeconds"),
		flowharness.Replace(srvURL, "http://127.0.0.1:<port>"), flowharness.Replace(strings.TrimPrefix(srvURL, "http://"), "127.0.0.1:<port>"),
		flowharness.Replace(f.dbPath, "/data/mcp.db"),
	}
	return append(opts, extra...)
}

func curlRule(action string, hosts, verbs []string) execrules.Rule {
	return execrules.Rule{Action: execcmd.Action(action), Tool: "curl", Verbs: verbs, Targets: hosts, Effects: []string{"*"}}
}

// setDbMcp applies one dbMcp settings patch and records the call under scenario/key for the UI half.
func (f *fixture) setDbMcp(t *testing.T, scenario, key string, patch *model.DbMcpPatch) {
	t.Helper()
	args := bridge.SettingsSetArgs{Patch: model.SettingsPatch{DbMcp: patch}}
	if _, err := f.app.W.Settings.Set(args); err != nil {
		t.Fatal(err)
	}
	f.app.Contract(t, scenario, "args:SettingsService.Set#"+key, args)
}

// stable pins what changes between runs inside a response text: timing, the Date header and the final URL's port.
// The patterns allow masked characters, since a kept secret masks digits inside the held text first.
func stable(s string) string {
	return volatile.ReplaceAllStringFunc(s, func(m string) string {
		switch {
		case strings.HasPrefix(m, `"elapsedMs"`):
			return `"elapsedMs":0`
		case strings.HasPrefix(m, `"finalUrl"`):
			return `"finalUrl":"<url>"`
		}
		return `"value":"<date>"`
	})
}

// usersURL is a /raw route answering usersJSON as application/json, whatever the method.
func usersURL(base string) string {
	return base + "/raw?ct=" + url.QueryEscape("application/json") + "&hex=" + hex.EncodeToString([]byte(usersJSON))
}

func (f *fixture) pendingResponse(t *testing.T, requestID string) bridge.DbMcpPendingResponse {
	t.Helper()
	held, err := f.app.W.DbMcp.PendingResponse(bridge.DbMcpApprovalArgs{RequestID: requestID})
	if err != nil {
		t.Fatal(err)
	}
	return held
}

// studioGrant opens a client on the per-session Studio server and returns release alone: the server side of
// the session ends (its kept variables are cleared, its parked approvals abandoned) while the client stays
// open to read the answer of a call that was waiting.
func (f *fixture) studioGrant(t *testing.T, id string) (*mcp.ClientSession, func()) {
	t.Helper()
	entry, release, err := f.app.W.DbMcpSessions.Grant(dbmcp.SessionIdentity{SessionID: id, Cwd: f.app.Work})
	if err != nil {
		t.Fatalf("grant session %s: %v", id, err)
	}
	client := mcp.NewClient(&mcp.Implementation{Name: "flow-studio-client", Version: "1"}, nil)
	sess, err := client.Connect(ctx, &mcp.StreamableClientTransport{
		Endpoint:   entry.URL,
		HTTPClient: &http.Client{Transport: headers(entry.Headers), Timeout: clientTimeout},
	}, nil)
	if err != nil {
		release()
		t.Fatalf("connect session %s: %v", id, err)
	}
	t.Cleanup(func() { _ = sess.Close(); release() })
	return sess, release
}

type apiResult struct {
	Status    int    `json:"status"`
	Body      string `json:"body"`
	Binary    bool   `json:"binary"`
	BodyBytes int    `json:"bodyBytes"`
	Truncated bool   `json:"truncated"`
	FinalURL  string `json:"finalUrl"`
}

// patchRules applies one exec rule list as the Exec pane does.
func (f *fixture) patchRules(t *testing.T, rules []execrules.Rule) {
	t.Helper()
	if _, err := f.app.W.Settings.Set(bridge.SettingsSetArgs{Patch: model.SettingsPatch{DbMcp: &model.DbMcpPatch{ExecRules: &rules}}}); err != nil {
		t.Fatal(err)
	}
}

func noSecret(t *testing.T, what string, parts ...string) {
	t.Helper()
	for _, p := range parts {
		if strings.Contains(p, apiSecret) {
			t.Errorf("%s holds the secret value", what)
		}
	}
}

func apiArgs(envID, method, url string, headers ...string) map[string]any {
	args := map[string]any{"environmentId": envID, "method": method, "url": url}
	var hs []map[string]string
	for i := 0; i+1 < len(headers); i += 2 {
		hs = append(hs, map[string]string{"name": headers[i], "value": headers[i+1]})
	}
	if hs != nil {
		args["headers"] = hs
	}
	return args
}

// finish answers the held response and returns the agent's result.
func (f *fixture) finish(t *testing.T, h heldCall, send bool) *mcp.CallToolResult {
	t.Helper()
	f.answerItems(t, send, h.req.Item.ID)
	return wait(t, h.pending)
}

// setDefault sets the curl default for every effect.
func (f *fixture) setDefault(t *testing.T, action string) {
	t.Helper()
	a := execcmd.Action(action)
	defaults := map[string]execcmd.Levels{"curl": {Read: a, Write: a, Destructive: a}}
	if _, err := f.app.W.Settings.Set(bridge.SettingsSetArgs{Patch: model.SettingsPatch{DbMcp: &model.DbMcpPatch{ExecDefaults: &defaults}}}); err != nil {
		t.Fatal(err)
	}
}

type responseItem struct {
	Method      string
	URL         string
	Host        string
	Environment *struct{ ID, Name, Color string }
	Status      int
	StatusText  string
	IsError     bool
	Scripted    bool
	Bytes       int
	RawBytes    int
	Class       string
	Reason      string
}

func (f *fixture) responseItem(t *testing.T, it approvals.Item) responseItem {
	t.Helper()
	if it.Kind != approvals.KindAPIResponse {
		t.Fatalf("item kind = %s, want api.response", it.Kind)
	}
	var p responseItem
	if err := json.Unmarshal(it.Payload, &p); err != nil {
		t.Fatal(err)
	}
	return p
}

func (f *fixture) keptValue(t *testing.T, name string) (keptvars.Entry, bool) {
	t.Helper()
	return f.app.W.Kept.Get(externalScope, name)
}

// keptNames lists the live kept variable names of scope.
func (f *fixture) keptNames(scope string) []string {
	var names []string
	for _, m := range f.app.W.Kept.List(scope) {
		names = append(names, m.Name)
	}
	return names
}

var volatile = regexp.MustCompile(`"elapsedMs":\d+|"value":"[A-Z][a-z]{2}, [^"]*GMT"|"finalUrl":"[^"]*"`)

const (
	apiSecret = "tok-9f2c1d7a-plain"
	devFile   = "dev.environment.yaml"
	bigID     = "9007199254740993"
	keptIDs   = `[9007199254740993,2]`
	usersJSON = `{"users":[{"id":9007199254740993,"email":"a@x.test","name":"Ann"},{"id":2,"email":"b@y.test","name":"Bob"}],"total":2}`
)

// apiEnv writes the "Dev" environment (token limited to hosts) and its secrets.
func (f *fixture) apiEnv(t *testing.T, hosts string, autoReads bool) (envID string) {
	t.Helper()
	f.writeDev(t, hosts, autoReads)
	for _, name := range []string{"dev.token", "dev.other"} {
		if _, err := f.app.W.ApiConfig.SetSecret(bridge.ApiSecretArgs{Name: name, Value: apiSecret}); err != nil {
			t.Fatal(err)
		}
	}
	envs, err := f.app.W.ApiFiles.EnvironmentList()
	if err != nil || len(envs) != 1 {
		t.Fatalf("EnvironmentList = %+v, %v", envs, err)
	}
	return envs[0].ID
}

func (f *fixture) apiSetup(t *testing.T, hosts string, autoReads bool) (*servers.HTTPServer, *mcp.ClientSession, string) {
	t.Helper()
	srv := flowharness.HTTP(t)
	f.base = srv.URL
	envID := f.apiEnv(t, hosts, autoReads)
	sess, err := f.connect(t, f.token(t))
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = sess.Close() })
	return srv, sess, envID
}
