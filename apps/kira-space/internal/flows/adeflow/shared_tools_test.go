package adeflow

import (
	"context"
	"encoding/base64"
	"encoding/json"
	"errors"
	"io/fs"
	"net/http"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/modelcontextprotocol/go-sdk/mcp"
	"go.yaml.in/yaml/v3"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/agentmcp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/approvals"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/dbmcp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/execrules"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/scriptruns"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/scripts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/terminal"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
	"github.com/kirathecat/kira-studio/internal/appevent"
	"github.com/kirathecat/kira-studio/internal/flowtest"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
)

func toolCall(tool string, args map[string]any) fakeagent.MCPCall {
	return fakeagent.MCPCall{Server: agentmcp.ServerName, Tool: tool, Tolerate: true, Args: args}
}

// stateCall is one state tool call of the fake agent; its result file is mcp-<action>-<n>.json.
func stateCall(action string, args map[string]any) fakeagent.MCPCall {
	return toolCall("state", map[string]any{"action": action, "args": args})
}

// stateReply reads a recorded state reply: the structured reply, or an MCP error's text.
func stateReply(t *testing.T, app *wireapp.App, name string) (reply map[string]any, errText string) {
	t.Helper()
	var raw []byte
	testx.WaitUntil(t, waitFor, func() bool {
		var err error
		raw, err = os.ReadFile(filepath.Join(app.FakeDir, name))
		return err == nil && json.Valid(raw)
	})
	var out map[string]any
	if err := json.Unmarshal(raw, &out); err != nil {
		t.Fatalf("%s: %v\n%s", name, err, raw)
	}
	if out["isError"] == true {
		text, _ := out["text"].(string)
		return nil, text
	}
	return out, ""
}

func replyItem(t *testing.T, reply map[string]any) map[string]any {
	t.Helper()
	items, _ := reply["items"].([]any)
	if len(items) == 0 {
		t.Fatalf("reply %v has no items", reply)
	}
	return items[0].(map[string]any)
}

// stateAction makes one state call with grant and returns its reply item.
func stateAction(t *testing.T, app *wireapp.App, grant testseam.Grant, action string, args map[string]any) map[string]any {
	t.Helper()
	res, err := app.AgentTools(grant).CallTool(ctx, &mcp.CallToolParams{Name: "state", Arguments: map[string]any{"action": action, "args": args}})
	if err != nil {
		t.Fatalf("state %s: %v", action, err)
	}
	if res.IsError {
		t.Fatalf("state %s: %s", action, resultText(res))
	}
	raw, err := json.Marshal(res.StructuredContent)
	if err != nil {
		t.Fatal(err)
	}
	var reply map[string]any
	if err := json.Unmarshal(raw, &reply); err != nil {
		t.Fatalf("state %s: %v\n%s", action, err, raw)
	}
	return replyItem(t, reply)
}

// spawnTask calls create_task with a new grant and returns the pending answer.
func spawnTask(t *testing.T, app *wireapp.App, who testseam.AgentGrantArgs, args agentmcp.CreateTaskArgs) <-chan spawnOutcome {
	t.Helper()
	grant, err := app.Test.AgentGrant(ctx, who)
	if err != nil {
		t.Fatalf("AgentGrant: %v", err)
	}
	sess := app.AgentTools(grant)
	out := make(chan spawnOutcome, 1)
	go func() {
		var o spawnOutcome
		res, err := sess.CallTool(context.Background(), &mcp.CallToolParams{Name: "create_task", Arguments: args})
		switch {
		case err != nil:
			o.err = err
		case res.IsError:
			o.err = errors.New(resultText(res))
		default:
			var raw []byte
			if raw, o.err = json.Marshal(res.StructuredContent); o.err == nil {
				o.err = json.Unmarshal(raw, &o.res)
			}
		}
		out <- o
	}()
	return out
}

func revOf(doc map[string]any) int {
	n, _ := doc["rev"].(int)
	return n
}

// stateYAML waits until the task's state.yaml parses and ok accepts it, then returns it.
func stateYAML(t *testing.T, app *wireapp.App, taskID string, ok func(map[string]any) bool) map[string]any {
	t.Helper()
	folder := dfFolder(t, app, taskID)
	var doc map[string]any
	testx.WaitUntil(t, waitFor, func() bool {
		raw, err := os.ReadFile(filepath.Join(folder, "state.yaml"))
		if err != nil {
			return false
		}
		var d map[string]any
		if yaml.Unmarshal(raw, &d) != nil {
			return false
		}
		doc = d
		return ok == nil || ok(d)
	})
	return doc
}

func hook(t *testing.T, app *wireapp.App, terminalID, payload string) string {
	t.Helper()
	hooks, err := app.Test.AgentHooks(ctx, testseam.AgentHooksArgs{Provider: "claude", TerminalID: terminalID, Command: "claude"})
	if err != nil {
		t.Fatalf("AgentHooks: %v", err)
	}
	if !hooks.Running || len(hooks.Env) == 0 {
		t.Fatalf("hooks not running: %+v", hooks)
	}
	cmd := exec.Command(filepath.Join(filepath.Dir(hooks.SettingsPath), "hook"))
	cmd.Env = append(os.Environ(), hooks.Env...)
	cmd.Stdin = strings.NewReader(payload)
	var stderr strings.Builder
	cmd.Stderr = &stderr
	out, err := cmd.Output()
	if err != nil {
		t.Fatalf("hook shim: %v\n%s%s", err, out, stderr.String())
	}
	if err := app.Test.FlushAgentHooks(ctx); err != nil {
		t.Fatalf("FlushAgentHooks: %v", err)
	}
	return string(out)
}

const sessionWindow = "w-main"

// openLaunch opens the agent terminal a Launch describes, as the renderer does.
func openLaunch(t *testing.T, app *wireapp.App, l adewire.Launch) {
	t.Helper()
	app.OpenAgent(t, terminal.OpenArgs{
		TerminalID: l.TerminalID, Cwd: l.Cwd, Cols: 100, Rows: 30, WindowKey: sessionWindow,
		Command: l.Command, LaunchKind: terminal.LaunchKindAgent,
	})
}

func sessionByID(t *testing.T, app *wireapp.App, id string) adewire.Session {
	t.Helper()
	res, err := app.W.AdeTask.Sessions(ctx)
	if err != nil {
		t.Fatal(err)
	}
	for _, s := range res.Sessions {
		if s.ID == id {
			return s
		}
	}
	t.Fatalf("no session %s in %+v", id, res.Sessions)
	return adewire.Session{}
}

// A stopped state waits out the tracker's grace window, shortened by the test.
func waitSession(t *testing.T, app *wireapp.App, id, state string) adewire.Session {
	t.Helper()
	var got adewire.Session
	wait := waitFor
	if state == "stopped" {
		wait = 10 * time.Second
	}
	testx.WaitUntil(t, wait, func() bool {
		res, _ := app.W.AdeTask.Sessions(ctx)
		for _, s := range res.Sessions {
			if s.ID == id {
				got = s
				return s.State == state
			}
		}
		return false
	})
	return got
}

// sessionEntry is an MCP server entry of a config file written for an agent.
type sessionEntry struct {
	URL     string            `json:"url"`
	Type    string            `json:"type"`
	Headers map[string]string `json:"headers"`
}

// grant is the entry as App.DbTools takes it.
func (e sessionEntry) grant() testseam.Grant {
	return testseam.Grant{URL: e.URL, Token: strings.TrimPrefix(e.Headers["Authorization"], "Bearer ")}
}

const dbSrvName = "kira-studio-session"

func mcpEntry(t *testing.T, raw, name string) (sessionEntry, bool) {
	t.Helper()
	var doc struct {
		Servers map[string]sessionEntry `json:"mcpServers"`
	}
	if err := json.Unmarshal([]byte(raw), &doc); err != nil {
		t.Fatalf("mcp config %q: %v", raw, err)
	}
	e, ok := doc.Servers[name]
	return e, ok
}

func tryPost(url, token string) (int, error) {
	body := `{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"flow","version":"1"}}}`
	req, err := http.NewRequestWithContext(ctx, http.MethodPost, url, strings.NewReader(body))
	if err != nil {
		return 0, err
	}
	req.Header.Set("Authorization", "Bearer "+token)
	req.Header.Set("Content-Type", "application/json")
	req.Header.Set("Accept", "application/json, text/event-stream")
	res, err := http.DefaultClient.Do(req)
	if err != nil {
		return 0, err
	}
	_ = res.Body.Close()
	return res.StatusCode, nil
}

func callTool(sess *mcp.ClientSession, tool string, args map[string]any) chan *mcp.CallToolResult {
	ch := make(chan *mcp.CallToolResult, 1)
	go func() {
		res, _ := sess.CallTool(ctx, &mcp.CallToolParams{Name: tool, Arguments: args})
		ch <- res
	}()
	return ch
}

func resultText(res *mcp.CallToolResult) string {
	var b strings.Builder
	for _, c := range res.Content {
		if tc, ok := c.(*mcp.TextContent); ok {
			b.WriteString(tc.Text)
		}
	}
	return b.String()
}

func await(t *testing.T, ch chan *mcp.CallToolResult) *mcp.CallToolResult {
	t.Helper()
	select {
	case res := <-ch:
		if res == nil {
			t.Fatal("tool call failed at the transport")
		}
		return res
	case <-time.After(waitFor):
		t.Fatal("tool call did not return")
		return nil
	}
}

func answerItem(t *testing.T, app *wireapp.App, it approvals.Item, approve bool) {
	t.Helper()
	res, err := app.W.ApprovalsSvc.Answer(approvals.AnswerArgs{IDs: []string{it.ID}, Approve: approve})
	if err != nil || len(res) != 1 || res[0].Error != "" {
		t.Fatalf("answer %s = %+v, %v", it.ID, res, err)
	}
}

const gitScenario = "ade-git-exec"

type gitFixture struct {
	app  *wireapp.App
	repo *repo
	api  string
	task adewire.Task
	sess *mcp.ClientSession
}

// grantGit opens a git-scope session client, as a session without db_mcp gets.
func grantGit(t *testing.T, app *wireapp.App, id, taskID, cwd string) *mcp.ClientSession {
	t.Helper()
	grant, err := app.Test.DbMcpGrant(ctx, testseam.DbMcpGrantArgs{SessionID: id, TaskID: taskID, Cwd: cwd, Scope: dbmcp.ScopeGit})
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = app.Test.Release(context.Background(), testseam.HoldArgs{ID: grant.ID}) })
	return app.DbTools(grant)
}

// git runs one command through exec and returns its result text and refusal or failure.
func (f *gitFixture) git(t *testing.T, command string) (string, bool) {
	t.Helper()
	res := await(t, callTool(f.sess, "exec", map[string]any{"command": command, "intent": "flow test"}))
	return resultText(res), res.IsError
}

func (f *gitFixture) mustGit(t *testing.T, command string) string {
	t.Helper()
	out, bad := f.git(t, command)
	if bad || strings.Contains(out, `"exitCode":`) && !strings.Contains(out, `"exitCode":0`) {
		t.Fatalf("%s = %s", command, out)
	}
	return out
}

// ask answers a rule-gated command's exec.run item, optionally recording it as contract key.
func (f *gitFixture) ask(t *testing.T, command, key string, approve bool) (string, bool) {
	t.Helper()
	ch := callTool(f.sess, "exec", map[string]any{"command": command, "intent": "flow test"})
	var it approvals.Item
	testx.WaitUntil(t, waitFor, func() bool {
		items, _ := f.app.W.ApprovalsSvc.List()
		for _, i := range items {
			if i.Kind == approvals.KindExecRun {
				it = i
				return true
			}
		}
		return false
	})
	if key != "" {
		f.app.Contract(t, gitScenario, key, it, flowtest.Mask("id", "requestId", "expiresAtMs", "createdAt", "expiresAt", "startedAt", "durationMs"))
	}
	answerItem(t, f.app, it, approve)
	res := await(t, ch)
	return resultText(res), res.IsError
}

func (f *gitFixture) call() agentmcp.SpaceCall { return agentmcp.SpaceCall{TaskID: f.task.ID} }

// addWorktree adds the task's worktree through Bash and returns its folder.
func (f *gitFixture) addWorktree(t *testing.T, branch, base string) string {
	t.Helper()
	return bashWorktree(t, f.app, filepath.Join(f.app.Work, "api"), f.task.ID, branch, base).Worktree
}

func (f *gitFixture) row(t *testing.T) adewire.Branch {
	t.Helper()
	return branchOf(t, board(t, f.app), f.task.ID, f.api)
}

func (f *gitFixture) rows(t *testing.T) map[string]adewire.Branch {
	t.Helper()
	out := map[string]adewire.Branch{}
	for _, br := range board(t, f.app).Branches {
		if br.TaskID == f.task.ID && br.Name != "" {
			out[br.Name] = br
		}
	}
	return out
}

func (f *gitFixture) noApprovalItems(t *testing.T) {
	t.Helper()
	items, err := f.app.W.ApprovalsSvc.List()
	if err != nil {
		t.Fatal(err)
	}
	if len(items) != 0 {
		t.Fatalf("approval items = %d, want none", len(items))
	}
}

// askOnPush sets the owner exec rule that makes every git push ask, until the test ends.
func (f *gitFixture) askOnPush(t *testing.T) {
	t.Helper()
	set := func(rules []execrules.Rule) {
		if _, err := f.app.W.Settings.Set(bridge.SettingsSetArgs{Patch: model.SettingsPatch{DbMcp: &model.DbMcpPatch{ExecRules: &rules}}}); err != nil {
			t.Fatal(err)
		}
	}
	set([]execrules.Rule{{Action: execcmd.Ask, Tool: "git", Verbs: []string{"push"}, Targets: []string{"*"}, Effects: []string{"*"}}})
	t.Cleanup(func() { set([]execrules.Rule{}) })
}

// gateFixture is gitFixture plus a second repo (web) and an origin for api.
type gateFixture struct {
	*gitFixture
	web     string
	webRepo *repo
	bare    *bareRepo
}

func newGateFixture(t *testing.T) *gateFixture {
	t.Helper()
	app := newApp(t)
	repo, bare := cloneWithMain(app, filepath.Join(app.Work, "api"))
	webRepo, _ := cloneWithMain(app, filepath.Join(app.Work, "web"))
	api, web := importRepo(t, app, repo.Dir), importRepo(t, app, webRepo.Dir)
	task := createTask(t, app, "Fix login", api.ID)
	f := &gitFixture{app: app, repo: repo, api: api.ID, task: task}
	f.sess = grantGit(t, app, "git-session", task.ID, repo.Dir)
	return &gateFixture{gitFixture: f, web: web.ID, webRepo: webRepo, bare: bare}
}

func artifactsOf(t *testing.T, app *wireapp.App, taskID string) adewire.ArtifactsResult {
	t.Helper()
	res, err := app.W.AdeTask.Artifacts(ctx, adewire.TaskArgs{TaskID: taskID})
	if err != nil {
		t.Fatalf("Artifacts: %v", err)
	}
	return res
}

func findArtifact(res adewire.ArtifactsResult, kind, title string) (adewire.Artifact, bool) {
	for _, a := range res.Artifacts {
		if a.Kind == kind && a.Title == title {
			return a, true
		}
	}
	return adewire.Artifact{}, false
}

func found(res adewire.ArtifactsResult) map[string]adewire.Artifact {
	out := map[string]adewire.Artifact{}
	for _, a := range res.Artifacts {
		if a.Source == "notes" {
			out[a.URL] = a
		}
	}
	return out
}

func handovers(t *testing.T, app *wireapp.App, taskID string) []adewire.Handover {
	t.Helper()
	res, err := app.W.AdeTask.Handovers(ctx, adewire.TaskArgs{TaskID: taskID})
	if err != nil {
		t.Fatal(err)
	}
	return res.Handovers
}

const (
	duScenario  = "ade-details-autoupdate"
	duQuiet     = 300 * time.Millisecond // the watch debounce
	boardWindow = 30 * time.Millisecond  // the board push coalescing window
)

var dfMask = flowtest.Mask("id", "taskId", "createdAt", "updatedAt", "sessionId", "expiresAt", "linkedAt", "addedAt")

func dfFolder(t *testing.T, app *wireapp.App, taskID string) string {
	t.Helper()
	res, err := app.W.AdeTask.DetailsFolder(ctx, adewire.TaskArgs{TaskID: taskID})
	if err != nil {
		t.Fatal(err)
	}
	return res.Path
}

func dfRead(t *testing.T, folder, rel string) string {
	t.Helper()
	raw, err := os.ReadFile(filepath.Join(folder, rel))
	if err != nil {
		t.Fatal(err)
	}
	return string(raw)
}

func dfWrite(t *testing.T, folder, rel, body string) {
	t.Helper()
	path := filepath.Join(folder, rel)
	if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(path, []byte(body), 0o644); err != nil {
		t.Fatal(err)
	}
}

func dfNotes(t *testing.T, folder string) []string {
	t.Helper()
	files, err := filepath.Glob(filepath.Join(folder, "notes", "*.md"))
	if err != nil {
		t.Fatal(err)
	}
	for i := range files {
		files[i], _ = filepath.Rel(folder, files[i])
	}
	return files
}

// dfNoApproval reports whether the approvals queue is empty: task file writes never queue one.
func dfNoApproval(t *testing.T, app *wireapp.App) bool {
	t.Helper()
	all, err := app.W.ApprovalsSvc.List()
	if err != nil {
		t.Fatal(err)
	}
	return len(all) == 0
}

func dfHandoverBodies(t *testing.T, app *wireapp.App, taskID string) []string {
	t.Helper()
	var out []string
	for _, h := range handovers(t, app, taskID) {
		out = append(out, h.State+": "+h.Body)
	}
	return out
}

// dfSync is the watcher's pass as session-1: named files, or every task file.
func dfSync(t *testing.T, app *wireapp.App, taskID string, rels ...string) string {
	t.Helper()
	return dfSyncAs(t, app, taskID, "session-1", rels...)
}

// dfSyncAs is dfSync as the named agent session.
func dfSyncAs(t *testing.T, app *wireapp.App, taskID, session string, rels ...string) string {
	t.Helper()
	if len(rels) == 0 {
		folder := dfFolder(t, app, taskID)
		_ = filepath.WalkDir(folder, func(p string, d fs.DirEntry, err error) error {
			rel, rerr := filepath.Rel(folder, p)
			if err != nil || rerr != nil || d.IsDir() || strings.HasPrefix(rel, ".") || strings.Contains(rel, "/.") {
				return nil
			}
			switch rel {
			case "README.md", "state.yaml":
			default:
				rels = append(rels, filepath.ToSlash(rel))
			}
			return nil
		})
	}
	res, err := app.Test.SyncTaskFiles(ctx, testseam.SyncTaskFilesArgs{TaskID: taskID, SessionID: session, Paths: rels})
	if err != nil {
		t.Fatal(err)
	}
	return res.Reply
}

// dwNotes writes another agent's note, then a newer user note; returns the older and newer rels.
func dwNotes(t *testing.T, app *wireapp.App, taskID, folder, agentBody string) (older, newer string) {
	t.Helper()
	older = "notes/20261101T100000-s2.md"
	dfWrite(t, folder, older, agentBody)
	if reply := dfSyncAs(t, app, taskID, "session-2", older); !strings.HasPrefix(reply, "accepted 1, invalid 0") {
		t.Fatalf("session-2 note reply = %q", reply)
	}
	const newBody = "Newer note."
	if _, err := app.W.AdeTask.AddNote(ctx, adewire.AddNoteArgs{TaskID: taskID, Body: newBody}); err != nil {
		t.Fatal(err)
	}
	for _, rel := range dfNotes(t, folder) {
		if dfRead(t, folder, rel) == newBody {
			newer = rel
		}
	}
	if newer == "" {
		t.Fatalf("notes = %v, want the newer note", dfNotes(t, folder))
	}
	return older, newer
}

func dwHold(t *testing.T) string {
	t.Helper()
	gate := filepath.Join(t.TempDir(), "gate")
	t.Cleanup(func() { _ = os.WriteFile(gate, nil, 0o644) })
	return gate
}

const proofTable = `{"columns":[{"name":"id","type":"number"}],"rows":[[1]]}`

// writeProof writes proofs/<slug>/proof.md with one table step per name in views and a markdown
// step with a mermaid fence for "markdown".
func writeProof(t *testing.T, folder, slug, name string, views ...string) {
	t.Helper()
	var b strings.Builder
	b.WriteString("---\nname: " + name + "\nsummary: Checks " + name + "\nsteps:\n")
	for i, v := range views {
		id := "s" + string(rune('1'+i))
		if v == "markdown" {
			b.WriteString("  - id: " + id + "\n    description: " + name + " flow\n    view: markdown\n    source: mermaid\n    inline: |\n      The flow of the form.\n\n      ```mermaid\n      flowchart TD\n        Form --> Check\n        Check --> Saved\n      ```\n")
			continue
		}
		b.WriteString("  - id: " + id + "\n    description: " + name + " rows\n    view: table\n    language: sql\n    source: postgres\n    query: select id from users\n    inline: " + proofTable + "\n")
	}
	b.WriteString("---\n")
	dfWrite(t, folder, "proofs/"+slug+"/proof.md", b.String())
}

func taskProofs(t *testing.T, app *wireapp.App, taskID string) []adewire.TaskProof {
	t.Helper()
	res, err := app.W.AdeTask.TaskProofs(ctx, adewire.TaskArgs{TaskID: taskID})
	if err != nil {
		t.Fatalf("TaskProofs: %v", err)
	}
	return res.Proofs
}

// autoFixture is a task on started repos api and web plus uncreated docs: two real branches and one
// draft.
type autoFixture struct {
	app            *wireapp.App
	task           string
	api, web, docs string
	apiBr, webBr   adewire.Branch
	docsBr         adewire.Branch
}

func newAutoFixture(t *testing.T, opts ...wireapp.Opt) *autoFixture {
	t.Helper()
	app := newApp(t, opts...)
	f := &autoFixture{app: app}
	byName := map[string]string{}
	for _, name := range []string{"api", "web", "docs"} {
		repo, _ := cloneWithMain(app, filepath.Join(app.Work, name))
		byName[name] = importRepo(t, app, repo.Dir).ID
	}
	f.api, f.web, f.docs = byName["api"], byName["web"], byName["docs"]
	task := createTask(t, app, "Fix login", f.api, f.web)
	f.task = task.ID
	for repo, name := range map[string]string{f.api: "feat/api-login", f.web: "feat/web-login"} {
		if _, err := app.W.AdeTask.SetTaskBranch(ctx, adewire.SetTaskBranchArgs{BranchID: branchOf(t, board(t, app), f.task, repo).ID, Name: name}); err != nil {
			t.Fatal(err)
		}
	}
	f.refresh(t)
	return f
}

func (f *autoFixture) refresh(t *testing.T) {
	t.Helper()
	b := board(t, f.app)
	f.apiBr, f.webBr = branchOf(t, b, f.task, f.api), branchOf(t, b, f.task, f.web)
	for _, br := range b.Branches {
		if br.TaskID == f.task && br.CodeRepoID == f.docs {
			f.docsBr = br
		}
	}
}

func (f *autoFixture) script(t *testing.T, fields scripts.CustomScriptFields) scripts.CustomScript {
	t.Helper()
	if fields.Color == "" {
		fields.Color = "blue"
	}
	rec, err := f.app.W.CustomScripts.Create(bridge.CustomScriptsCreateArgs{Fields: fields})
	if err != nil {
		t.Fatalf("create script %q: %v", fields.Name, err)
	}
	return rec
}

func (f *autoFixture) preview(t *testing.T, args scriptruns.RunArgs) scriptruns.Preview {
	t.Helper()
	pv, err := f.app.W.ScriptRuns.Preview(args)
	if err != nil {
		t.Fatalf("Preview: %v", err)
	}
	return pv
}

func (f *autoFixture) run(t *testing.T, id, state string) scriptruns.Run {
	t.Helper()
	var r scriptruns.Run
	testx.WaitUntil(t, waitFor, func() bool {
		got, err := f.app.W.ScriptRuns.Get(scriptruns.IDArgs{ID: id})
		r = got
		return err == nil && got.State == state
	})
	return r
}

func (f *autoFixture) start(t *testing.T, args scriptruns.RunArgs) scriptruns.Started {
	t.Helper()
	started, err := f.app.W.ScriptRuns.Start(scriptruns.StartArgs{RunArgs: args, Hash: f.preview(t, args).Hash})
	if err != nil {
		t.Fatalf("Start: %v", err)
	}
	return started
}

func terminalOutput(t *testing.T, app *wireapp.App, window, terminalID string) string {
	t.Helper()
	var sb strings.Builder
	for _, ev := range app.Events.Since(0, appevent.ChannelTerminal) {
		var e terminal.Event
		ev.Decode(t, &e)
		if e.TerminalID != terminalID || ev.Window != window {
			continue
		}
		raw, _ := base64.StdEncoding.DecodeString(e.Data)
		sb.Write(raw)
	}
	return sb.String()
}

const secretValue = "p513-saved-token"

func normalScript(t *testing.T, app *wireapp.App, fields scripts.CustomScriptFields, secret map[string]*string) {
	t.Helper()
	fields.Kind, fields.Color = scripts.KindScript, "blue"
	if _, err := app.W.CustomScripts.Create(bridge.CustomScriptsCreateArgs{Fields: fields, SecretValues: secret}); err != nil {
		t.Fatalf("create script %q: %v", fields.Name, err)
	}
}

func requiredServices(t *testing.T, f *autoFixture, taskID string) adewire.RequiredServices {
	t.Helper()
	got, err := f.app.W.AdeTask.RequiredServices(ctx, adewire.TaskArgs{TaskID: taskID})
	if err != nil {
		t.Fatalf("RequiredServices: %v", err)
	}
	return got
}

func serviceOf(t *testing.T, got adewire.RequiredServices, script, branchID string) adewire.RequiredService {
	t.Helper()
	for _, s := range got.Items {
		if s.Script == script && s.BranchID == branchID {
			return s
		}
	}
	t.Fatalf("no service %q on branch %q in %+v", script, branchID, got.Items)
	return adewire.RequiredService{}
}

// startInTerminal starts a normal script run and opens its terminal, like the Run dialog; the run
// row appears when the terminal opens.
func startInTerminal(t *testing.T, f *autoFixture, rec scripts.CustomScript, args scriptruns.RunArgs, win, term string) scriptruns.Run {
	t.Helper()
	started := f.start(t, args)
	if started.Terminal == nil {
		t.Fatalf("Start = %+v, want a terminal launch", started)
	}
	if _, err := f.app.W.Terminal.Open(terminal.OpenArgs{
		TerminalID: term, WindowKey: win, Cols: 80, Rows: 24, LaunchKind: terminal.LaunchKindScript,
		ScriptID: rec.ID, ScriptLaunchToken: started.Terminal.Token,
	}); err != nil {
		t.Fatal(err)
	}
	var run scriptruns.Run
	testx.WaitUntil(t, waitFor, func() bool {
		runs, err := f.app.W.ScriptRuns.List(scriptruns.ListArgs{})
		for _, r := range runs {
			if err == nil && r.TerminalID == term && r.State == "running" {
				run = r
				return true
			}
		}
		return false
	})
	return run
}
