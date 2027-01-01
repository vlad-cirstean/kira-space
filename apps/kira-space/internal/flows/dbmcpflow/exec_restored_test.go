package dbmcpflow

import (
	"encoding/json"
	"fmt"
	"regexp"
	"strings"
	"testing"

	"github.com/modelcontextprotocol/go-sdk/mcp"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/approvals"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/execrules"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
	"github.com/kirathecat/kira-studio/internal/flowtest"
)

func (f *fixture) writeDev(t *testing.T, hosts string, autoReads bool) {
	t.Helper()
	text := "name: Dev\ncolor: green\nagentAutoApproveReads: " + fmt.Sprint(autoReads) + "\nvariables:\n" +
		"  - name: base_url\n    value: BASE\n    agent: true\n" +
		"  - name: token\n    secret: ${secret:dev.token}\n    agent: true\n    agentHosts: [" + hosts + "]\n" +
		"  - name: other\n    secret: ${secret:dev.other}\n"
	f.app.WriteEnvironmentFile(t, devFile, []byte(strings.Replace(text, "BASE", f.base, 1)))
}

var expiresIn = regexp.MustCompile(`"expiresInSeconds":\d+`)

func keepNames(keep []bridge.DbMcpPendingKeep) []string {
	var names []string
	for _, k := range keep {
		names = append(names, k.Name)
	}
	return names
}

// stableHeld masks the held text and raw response's varying timing digits.
func stableHeld(h bridge.DbMcpPendingResponse) bridge.DbMcpPendingResponse {
	h.Text, h.Raw = stable(h.Text), stable(h.Raw)
	return h
}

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

// heldCall is an exec curl whose response waits for review.
type heldCall struct {
	pending chan callOutcome
	req     pendingReq
	held    bridge.DbMcpPendingResponse
}

// e2eOpts masks volatile fields and replaces the test server's address, for every API scenario.
func (f *fixture) e2eOpts(srvURL string, extra ...wireapp.ContractOption) []wireapp.ContractOption {
	opts := []wireapp.ContractOption{
		flowtest.Mask("createdAt", "expiresAt", "cwd", "environment.id", "expiresInSeconds"),
	}
	opts = append(opts, urlMasks(srvURL)...)
	opts = append(opts, flowtest.Replace(f.dbPath, "/data/mcp.db"))
	return append(opts, extra...)
}

func curlRule(action string, hosts, verbs []string) execrules.Rule {
	return execrules.Rule{Action: execcmd.Action(action), Tool: "curl", Verbs: verbs, Targets: hosts, Effects: []string{"*"}}
}

// setDbMcp applies a dbMcp settings patch, recording it for the UI half.
func (f *fixture) setDbMcp(t *testing.T, scenario, key string, patch *model.DbMcpPatch) {
	t.Helper()
	args := f.setSettings(t, model.SettingsPatch{DbMcp: patch})
	f.app.Contract(t, scenario, "args:SettingsService.Set#"+key, args)
}

// stable pins timing, the Date header and the final URL's port; patterns allow masked characters
// since a kept secret masks digits first.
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

func (f *fixture) pendingResponse(t *testing.T, requestID string) bridge.DbMcpPendingResponse {
	t.Helper()
	held, err := f.app.W.DbMcp.PendingResponse(bridge.DbMcpApprovalArgs{RequestID: requestID})
	if err != nil {
		t.Fatal(err)
	}
	return held
}

// studioGrant is studioSession whose release only revokes the grant: the client stays open, so a
// waiting call ends from the server side.
func (f *fixture) studioGrant(t *testing.T, id string) (*mcp.ClientSession, func()) {
	t.Helper()
	sess, release := f.grantSession(t, testseam.DbMcpGrantArgs{SessionID: id, Cwd: f.app.Work})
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

func (f *fixture) patchRules(t *testing.T, rules []execrules.Rule) {
	t.Helper()
	f.setSettings(t, model.SettingsPatch{DbMcp: &model.DbMcpPatch{ExecRules: &rules}})
}

func noSecret(t *testing.T, what string, parts ...string) {
	t.Helper()
	for _, p := range parts {
		if strings.Contains(p, apiSecret) {
			t.Errorf("%s holds the secret value", what)
		}
	}
}

func (f *fixture) finish(t *testing.T, h heldCall, send bool) *mcp.CallToolResult {
	t.Helper()
	f.answerItems(t, send, h.req.Item.ID)
	return wait(t, h.pending)
}

func (f *fixture) setDefault(t *testing.T, action string) {
	t.Helper()
	a := execcmd.Action(action)
	f.setDefaults(t, map[string]execcmd.Levels{"curl": {Read: a, Write: a, Destructive: a}})
}

type responseItem struct {
	Method      string
	URL         string
	Host        string
	Environment *struct{ ID, Name, Color string }
	Status      int
	StatusText  string
	IsError     bool
	Bytes       int
	RawBytes    int
	Class       string
	Reason      string
}

func (f *fixture) keptValue(t *testing.T, name string) (keptEntry, bool) {
	t.Helper()
	return f.keptEntry(t, externalScope, name)
}

func (f *fixture) keptNames(t *testing.T, scope string) []string {
	t.Helper()
	var names []string
	for _, m := range f.keptIn(t, scope) {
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
)

// apiEnv writes the "Dev" environment (token limited to hosts) and its secrets.
func (f *fixture) apiEnv(t *testing.T, hosts string, autoReads bool) (envID string) {
	t.Helper()
	f.writeDev(t, hosts, autoReads)
	for _, name := range []string{"dev.token", "dev.other"} {
		if _, err := f.app.W.ApiConfig.SetSecret(bridge.ApiSecretArgs{Owner: "environments", Name: name, Value: apiSecret}); err != nil {
			t.Fatal(err)
		}
	}
	envs, err := f.app.W.Environments.List()
	if err != nil || len(envs) != 1 {
		t.Fatalf("EnvironmentList = %+v, %v", envs, err)
	}
	return envs[0].ID
}
