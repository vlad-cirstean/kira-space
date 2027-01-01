package dbmcpflow

import (
	"bytes"
	"encoding/base64"
	"encoding/json"
	"io/fs"
	"net/http"
	"net/url"
	"os"
	"path/filepath"
	"strconv"
	"strings"
	"sync"
	"testing"

	"github.com/modelcontextprotocol/go-sdk/mcp"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/approvals"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/oplog"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
	"github.com/kirathecat/kira-studio/internal/ids"
)

// captureLog makes the app log at debug to its own file, which leakHits then reads.
func (f *fixture) captureLog(t *testing.T) {
	t.Helper()
	level := "debug"
	f.setSettings(t, model.SettingsPatch{Advanced: &model.AdvancedPatch{GitLogLevel: &level}})
	f.logged = true
}

// probeDebug makes the app write a debug line: a send that uses a secret reference logs the
// reference's name at debug, and the dead port fails it before anything leaves the machine.
func (f *fixture) probeDebug(t *testing.T) {
	t.Helper()
	env := f.app.SeedEnvironment(t, "Log probe", wireapp.APIVar{Name: "logProbe", Value: "not-a-secret", Secret: true})
	_, err := f.app.W.Http.Send(ctx, bridge.HttpSendArgs{
		OpID: ids.NewID(), TabID: "log-probe", Method: "GET", URL: "http://127.0.0.1:1/{{logProbe}}", EnvironmentID: env.ID,
	})
	if err == nil {
		t.Fatal("the send to a dead port succeeded")
	}
}

// appLog is the log files of the app and of a block in its own program, which must hold a debug
// line: an empty log proves nothing.
func (f *fixture) appLog(t *testing.T) string {
	t.Helper()
	f.probeDebug(t)
	files, err := filepath.Glob(filepath.Join(f.app.SpaceHome, "logs", "*.log"))
	if err != nil {
		t.Fatal(err)
	}
	var b strings.Builder
	for _, p := range files {
		data, err := os.ReadFile(p)
		if err != nil {
			t.Fatal(err)
		}
		b.Write(data)
	}
	if !strings.Contains(b.String(), "DEBUG") {
		t.Fatalf("the app log holds no debug line (%d bytes in %v)", b.Len(), files)
	}
	return b.String()
}

// studioSession opens an MCP client as session id; release clears its kept variables and parked
// approvals.
func (f *fixture) studioSession(t *testing.T, id string) (*mcp.ClientSession, func()) {
	t.Helper()
	return f.studioSessionAs(t, testseam.DbMcpGrantArgs{SessionID: id, Cwd: f.app.Work})
}

// studioSessionAs is studioSession for a session with the given identity (task and step included).
func (f *fixture) studioSessionAs(t *testing.T, ident testseam.DbMcpGrantArgs) (*mcp.ClientSession, func()) {
	t.Helper()
	sess, release := f.grantSession(t, ident)
	var closed sync.Once
	end := func() {
		closed.Do(func() {
			_ = sess.Close()
			release()
		})
	}
	t.Cleanup(end)
	return sess, end
}

// grantSession grants ident a token and connects a client with it; release ends the grant.
func (f *fixture) grantSession(t *testing.T, ident testseam.DbMcpGrantArgs) (*mcp.ClientSession, func()) {
	t.Helper()
	grant, err := f.app.Test.DbMcpGrant(ctx, ident)
	if err != nil {
		t.Fatalf("grant session %s: %v", ident.SessionID, err)
	}
	release := sync.OnceFunc(func() {
		if err := f.app.Test.Release(ctx, testseam.HoldArgs{ID: grant.ID}); err != nil {
			t.Errorf("release session %s: %v", ident.SessionID, err)
		}
	})
	client := mcp.NewClient(&mcp.Implementation{Name: "flow-studio-client", Version: "1"}, nil)
	sess, err := client.Connect(ctx, &mcp.StreamableClientTransport{
		Endpoint:   grant.URL,
		HTTPClient: &http.Client{Transport: headers{"Authorization": "Bearer " + grant.Token}, Timeout: clientTimeout},
	}, nil)
	if err != nil {
		release()
		t.Fatalf("connect session %s: %v", ident.SessionID, err)
	}
	return sess, release
}

type headers map[string]string

func (h headers) RoundTrip(r *http.Request) (*http.Response, error) {
	r = r.Clone(r.Context())
	for k, v := range h {
		r.Header.Set(k, v)
	}
	return http.DefaultTransport.RoundTrip(r)
}

func (f *fixture) keptID(t *testing.T, scope, name string) string {
	t.Helper()
	for _, m := range f.keptIn(t, scope) {
		if m.Name == name {
			return m.ID
		}
	}
	t.Fatalf("no kept variable %q in scope %q", name, scope)
	return ""
}

func (f *fixture) waitQueue(t *testing.T, n int) []approvals.Item { return f.items(t, n) }

func (f *fixture) opsRecent(t *testing.T) []oplog.Record {
	t.Helper()
	recs, err := f.app.W.Ops.Recent(bridge.OpsRecentArgs{Limit: 500})
	if err != nil {
		t.Fatal(err)
	}
	return recs
}

// leakForms are the shapes value takes into a request, computed here, not by the code under test.
func leakForms(t testing.TB, value string) []string {
	t.Helper()
	if value == "" {
		t.Fatal("leak check needs a value")
	}
	j, err := json.Marshal(value)
	if err != nil {
		t.Fatal(err)
	}
	var plain bytes.Buffer
	enc := json.NewEncoder(&plain)
	enc.SetEscapeHTML(false)
	if err := enc.Encode(value); err != nil {
		t.Fatal(err)
	}
	noHTML := strings.TrimSuffix(plain.String(), "\n")
	return []string{
		value,
		string(j[1 : len(j)-1]),
		noHTML[1 : len(noHTML)-1],
		url.QueryEscape(value),
		url.PathEscape(value),
		base64.StdEncoding.EncodeToString([]byte(value)),
		base64.RawURLEncoding.EncodeToString([]byte(value)),
	}
}

func (f *fixture) leakHits(t *testing.T, value string, agentTexts ...string) []string {
	t.Helper()
	forms := leakForms(t, value)
	var hits []string
	check := func(where, haystack string) {
		for _, form := range forms {
			if strings.Contains(haystack, form) {
				hits = append(hits, where+" holds "+form)
				return
			}
		}
	}
	for i, s := range agentTexts {
		check("agent text "+string(rune('0'+i%10)), s)
	}
	check("ops", mustJSON(t, f.opsRecent(t)))
	if f.logged {
		// The log is text: a value may also show Go-quoted.
		quoted := strconv.Quote(value)
		forms = append(forms, quoted[1:len(quoted)-1])
		check("slog", f.appLog(t))
	}
	check("events", mustJSON(t, f.app.Events.Since(0, "")))
	check("approvals", mustJSON(t, f.list(t)))
	prompts, err := f.app.W.PromptsSvc.List()
	if err != nil {
		t.Fatal(err)
	}
	check("prompts", mustJSON(t, prompts))
	kept, err := f.app.W.KeptVars.List()
	if err != nil {
		t.Fatal(err)
	}
	check("kept list", mustJSON(t, kept))
	check("external tools", f.toolList(t, f.session(t)))
	studio, end := f.studioSession(t, "leak-probe")
	check("studio tools", f.toolList(t, studio))
	end()
	err = filepath.WalkDir(f.app.SpaceHome, func(p string, d fs.DirEntry, err error) error {
		if err != nil || d.IsDir() {
			return err
		}
		b, rerr := os.ReadFile(p)
		if rerr != nil {
			return rerr
		}
		check("file "+strings.TrimPrefix(p, f.app.SpaceHome), string(b))
		return nil
	})
	if err != nil {
		t.Fatal(err)
	}
	return hits
}

// noLeak fails when value, in any form, shows up in agent text or recorded state.
func (f *fixture) noLeak(t *testing.T, value string, agentTexts ...string) {
	t.Helper()
	for _, h := range f.leakHits(t, value, agentTexts...) {
		t.Errorf("leak: %s", h)
	}
}

func (f *fixture) toolList(t *testing.T, sess *mcp.ClientSession) string {
	t.Helper()
	list, err := sess.ListTools(ctx, nil)
	if err != nil {
		t.Fatal(err)
	}
	return mustJSON(t, list.Tools)
}
