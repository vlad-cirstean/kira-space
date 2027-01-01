package dbmcpflow

import (
	"encoding/hex"
	"net/url"
	"strings"
	"testing"
	"time"

	"github.com/modelcontextprotocol/go-sdk/mcp"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/servers"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/approvals"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/execrules"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/internal/flowtest"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// Exec-side helpers: curl through exec instead of api_request.

func sq(s string) string { return "'" + strings.ReplaceAll(s, "'", `'\''`) + "'" }

// curlCmd builds a curl command line from raw flag fragments.
func curlCmd(method, url string, flags ...string) string {
	parts := append([]string{"curl", "-X", method, sq(url)}, flags...)
	return strings.Join(parts, " ")
}

func hdr(name, value string) string { return "-H " + sq(name+": "+value) }

// execCurlArgs builds the exec call for one curl command; the declared effect follows the method.
func execCurlArgs(envID, command string) map[string]any {
	effect := "write"
	switch {
	case strings.HasPrefix(command, "curl -X GET"), strings.HasPrefix(command, "curl -X HEAD"), strings.HasPrefix(command, "curl -X OPTIONS"):
		effect = "read"
	case strings.HasPrefix(command, "curl -X DELETE"):
		effect = "destructive"
	}
	a := execCall(command, effect, false)
	if envID != "" {
		a["environmentId"] = envID
	}
	return a
}

func execJSONPost(envID, url, body string) map[string]any {
	return execCurlArgs(envID, curlCmd("POST", url, hdr("Content-Type", "application/json"), "--data "+sq(body)))
}

func execInputGet(envID, url string) map[string]any {
	args := execCurlArgs(envID, curlCmd("GET", url))
	args["inputs"] = []string{"apikey"}
	return args
}

// setExecTool toggles the exec tool as the Settings pane does.
func (f *fixture) setExecTool(t *testing.T, on bool) {
	t.Helper()
	if _, err := f.app.W.Settings.Set(bridge.SettingsSetArgs{Patch: model.SettingsPatch{DbMcp: &model.DbMcpPatch{ExecTool: &on}}}); err != nil {
		t.Fatal(err)
	}
}

// execSetup writes the Dev environment, turns exec on and opens a session; curl asks by default.
func (f *fixture) execSetup(t *testing.T, hosts string, autoReads bool) (*servers.HTTPServer, *mcp.ClientSession, string) {
	t.Helper()
	srv := rig.HTTP(t)
	f.base = srv.URL
	f.writeDev(t, hosts, autoReads)
	for _, name := range []string{"dev.token", "dev.other"} {
		if _, err := f.app.W.ApiConfig.SetSecret(bridge.ApiSecretArgs{Owner: "environments", Name: name, Value: apiSecret}); err != nil {
			t.Fatal(err)
		}
	}
	f.setExecTool(t, true)
	f.setDefaults(t, nil)
	envs, err := f.app.W.Environments.List()
	if err != nil || len(envs) != 1 {
		t.Fatalf("EnvironmentList = %+v, %v", envs, err)
	}
	sess, err := f.connect(t, f.token(t))
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = sess.Close() })
	return srv, sess, envs[0].ID
}

// allowCurl lets every curl request through without a card.
func (f *fixture) allowCurl(t *testing.T) {
	t.Helper()
	f.patchRules(t, []execrules.Rule{curlRule("allow", []string{"*"}, []string{"*"})})
}

func (f *fixture) setExecReview(t *testing.T, tool string, c execcmd.ReviewClasses) {
	t.Helper()
	m := map[string]execcmd.ReviewClasses{tool: c}
	if _, err := f.app.W.Settings.Set(bridge.SettingsSetArgs{Patch: model.SettingsPatch{DbMcp: &model.DbMcpPatch{ExecReview: &m}}}); err != nil {
		t.Fatal(err)
	}
}

// startExecHeld calls exec and waits until its response item shows.
func (f *fixture) startExecHeld(t *testing.T, sess *mcp.ClientSession, args map[string]any) heldCall {
	t.Helper()
	pending := callToolAsync(sess, "exec", args)
	testx.WaitUntil(t, 10*time.Second, func() bool { return f.stageNow(t) == "response" })
	req := f.pending(t)
	return heldCall{pending: pending, req: req, held: f.pendingResponse(t, req.RequestID)}
}

const execUsersJSON = `{"users":[{"id":9007199254740993,"email":"a@x.test","name":"Ann"},{"id":2,"email":"b@y.test","name":"Bob"}],"total":2}`

// rawJSONURL is a /raw route answering body as application/json.
func rawJSONURL(base, body string) string {
	return base + "/raw?ct=" + url.QueryEscape("application/json") + "&hex=" + hex.EncodeToString([]byte(body))
}

// execUsersURL is a /raw route answering execUsersJSON.
func execUsersURL(base string) string { return rawJSONURL(base, execUsersJSON) }

type execReviewItem struct {
	Tool      string
	Effect    string
	View      *struct{ Raw string }
	IsError   bool
	Bytes     int
	Requested bool
	Reason    string
	ExitCode  *int
	Response  *responseItem
}

func (f *fixture) execReviewItem(t *testing.T, it approvals.Item) execReviewItem {
	t.Helper()
	if it.Kind != approvals.KindExecResponse {
		t.Fatalf("item kind = %s, want exec.response", it.Kind)
	}
	return payloadAs[execReviewItem](t, it)
}

// startExecHeldFromQueue waits for the oldest response item and returns it with its held output.
func (f *fixture) startExecHeldFromQueue(t *testing.T) heldCall {
	t.Helper()
	testx.WaitUntil(t, 10*time.Second, func() bool { return f.stageNow(t) == "response" })
	req := f.pending(t)
	return heldCall{req: req, held: f.pendingResponse(t, req.RequestID)}
}

// urlMasks replace the test server's address, so a contract holds no port.
func urlMasks(u string) []wireapp.ContractOption {
	return []wireapp.ContractOption{
		flowtest.Replace(u, "http://127.0.0.1:<port>"), flowtest.Replace(strings.TrimPrefix(u, "http://"), "127.0.0.1:<port>"),
	}
}
