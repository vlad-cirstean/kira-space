package adeflow_test

import (
	"context"
	"encoding/base64"
	"encoding/json"
	"errors"
	"fmt"
	"io/fs"
	"net/http"
	"os"
	"os/exec"
	"path/filepath"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/modelcontextprotocol/go-sdk/mcp"
	"go.yaml.in/yaml/v3"
	_ "modernc.org/sqlite"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/ade"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/dbmcp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execrules"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/fakehost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitreview"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/hosts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/repocfg"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/repocfg/repocfgtest"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/appevent"
	"github.com/kirathecat/kira-studio/internal/approvals"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeclock"
	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/scriptruns"
	"github.com/kirathecat/kira-studio/internal/scripts"
	"github.com/kirathecat/kira-studio/internal/shell"
	"github.com/kirathecat/kira-studio/internal/terminal"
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
func stateReply(t *testing.T, app *flowharness.App, name string) (reply map[string]any, errText string) {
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

// sortedRows are the task's rows by name, the order the contract stores.
func (f *brFixture) sortedRows(t *testing.T) []adewire.Branch {
	t.Helper()
	rows := branchesOf(t, f.app, f.task.ID)
	slices.SortFunc(rows, func(a, b adewire.Branch) int { return strings.Compare(a.Name, b.Name) })
	return rows
}

func artifactsOf(t *testing.T, app *flowharness.App, taskID string) adewire.ArtifactsResult {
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

// autoFixture is a task on started repos api and web plus uncreated docs: two real branches and one
// draft.
type autoFixture struct {
	app            *flowharness.App
	task           string
	api, web, docs string
	apiBr, webBr   adewire.Branch
	docsBr         adewire.Branch
}

func newAutoFixture(t *testing.T, opts ...flowharness.Opt) *autoFixture {
	t.Helper()
	app := flowharness.New(t, opts...)
	f := &autoFixture{app: app}
	ids := map[string]string{}
	for _, name := range []string{"api", "web", "docs"} {
		repo, _ := cloneWithMain(app, filepath.Join(app.Work, name))
		ids[name] = importRepo(t, app, repo.Dir).ID
	}
	f.api, f.web, f.docs = ids["api"], ids["web"], ids["docs"]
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

func terminalOutput(app *flowharness.App, window, terminalID string) string {
	var sb strings.Builder
	for _, ev := range app.Events.Since(0, appevent.ChannelTerminal) {
		e, ok := ev.Data.(terminal.Event)
		if !ok || e.TerminalID != terminalID || ev.Window != window {
			continue
		}
		raw, _ := base64.StdEncoding.DecodeString(e.Data)
		sb.Write(raw)
	}
	return sb.String()
}

func errCode(err error) string {
	var ie *ipcerr.Error
	if errors.As(err, &ie) {
		return ie.Code
	}
	return ""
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

type brFixture struct {
	app     *flowharness.App
	repo    *flowharness.Repo // the api clone
	webRepo *flowharness.Repo
	api     string
	web     string
	task    adewire.Task
	sid     string // last session started
}

// newBRFixture registers api and web and makes a task on both (or api alone).
func newBRFixture(t *testing.T, actions []fakeagent.Action, both bool, opts ...flowharness.Opt) *brFixture {
	t.Helper()
	app := flowharness.New(t, append([]flowharness.Opt{flowharness.WithTrackerGrace(time.Second)}, opts...)...)
	claude(app, map[string][]fakeagent.Action{"*": actions})
	apiRepo, _ := cloneWithMain(app, filepath.Join(app.Work, "api"))
	webRepo, _ := cloneWithMain(app, filepath.Join(app.Work, "web"))
	api, web := importRepo(t, app, apiRepo.Dir), importRepo(t, app, webRepo.Dir)
	ids := []string{api.ID}
	if both {
		ids = append(ids, web.ID)
	}
	return &brFixture{app: app, repo: apiRepo, webRepo: webRepo, api: api.ID, web: web.ID, task: createTask(t, app, "Fix login", ids...)}
}

// start names the task's api branch and opens an ad hoc agent session on it.
func (f *brFixture) start(t *testing.T, branch string) adewire.Launch {
	t.Helper()
	l := f.app.LaunchAgentOn(t, f.task.ID, f.api, branch)
	f.app.OpenLaunch(t, l)
	f.sid = l.SessionID
	return l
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

func answerItem(t *testing.T, app *flowharness.App, it approvals.Item, approve bool) {
	t.Helper()
	res, err := app.W.ApprovalsSvc.Answer(approvals.AnswerArgs{IDs: []string{it.ID}, Approve: approve})
	if err != nil || len(res) != 1 || res[0].Error != "" {
		t.Fatalf("answer %s = %+v, %v", it.ID, res, err)
	}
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

const (
	duScenario  = "ade-details-autoupdate"
	duQuiet     = 300 * time.Millisecond // the watch debounce
	boardWindow = 30 * time.Millisecond  // the board push coalescing window
)

var dfMask = flowharness.Mask("id", "taskId", "createdAt", "updatedAt", "sessionId", "expiresAt", "linkedAt", "addedAt")

func dfFolder(t *testing.T, app *flowharness.App, taskID string) string {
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
func dfNoApproval(t *testing.T, app *flowharness.App) bool {
	t.Helper()
	all, err := app.W.ApprovalsSvc.List()
	if err != nil {
		t.Fatal(err)
	}
	return len(all) == 0
}

func dfHandoverBodies(t *testing.T, app *flowharness.App, taskID string) []string {
	t.Helper()
	var out []string
	for _, h := range handovers(t, app, taskID) {
		out = append(out, h.State+": "+h.Body)
	}
	return out
}

// dfSync is the watcher's pass as session-1: named files, or every task file.
func dfSync(t *testing.T, app *flowharness.App, taskID string, rels ...string) string {
	t.Helper()
	return dfSyncAs(t, app, taskID, "session-1", rels...)
}

// dfSyncAs is dfSync as the named agent session.
func dfSyncAs(t *testing.T, app *flowharness.App, taskID, session string, rels ...string) string {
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
	reply, err := app.W.AdeBoard.SyncTaskFiles(ctx, agentmcp.SpaceCall{TaskID: taskID, SessionID: session}, rels)
	if err != nil {
		t.Fatal(err)
	}
	return reply
}

// dwNotes writes another agent's note, then a newer user note; returns the older and newer rels.
func dwNotes(t *testing.T, app *flowharness.App, taskID, folder, agentBody string) (older, newer string) {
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

func found(res adewire.ArtifactsResult) map[string]adewire.Artifact {
	out := map[string]adewire.Artifact{}
	for _, a := range res.Artifacts {
		if a.Source == "notes" {
			out[a.URL] = a
		}
	}
	return out
}

const gitScenario = "ade-git-exec"

func gitIn(t *testing.T, dir string, args ...string) string {
	t.Helper()
	out, err := exec.Command("git", append([]string{"-C", dir}, args...)...).CombinedOutput()
	if err != nil {
		t.Fatalf("git %s in %s: %v\n%s", strings.Join(args, " "), dir, err, out)
	}
	return strings.TrimSpace(string(out))
}

type gitFixture struct {
	app  *flowharness.App
	repo *flowharness.Repo
	api  string
	task adewire.Task
	sess *mcp.ClientSession
}

// grantGit opens a git-scope session client, as a session without db_mcp gets.
func grantGit(t *testing.T, app *flowharness.App, id, taskID, cwd string) *mcp.ClientSession {
	t.Helper()
	entry, release, err := app.W.DbMcpSessions.Grant(dbmcp.SessionIdentity{SessionID: id, TaskID: taskID, Cwd: cwd, Scope: dbmcp.ScopeGit})
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(release)
	sess := sessionClient(t, sessionEntry{URL: entry.URL, Headers: entry.Headers})
	t.Cleanup(func() { _ = sess.Close() })
	return sess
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
		f.app.Contract(t, gitScenario, key, it, flowharness.Mask("id", "requestId", "expiresAtMs", "createdAt", "expiresAt", "startedAt", "durationMs"))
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

// gateFixture is gitFixture plus a second repo (web) and an origin for api.
type gateFixture struct {
	*gitFixture
	web     string
	webRepo *flowharness.Repo
	bare    *flowharness.Bare
}

func newGateFixture(t *testing.T) *gateFixture {
	t.Helper()
	app := flowharness.New(t)
	repo, bare := cloneWithMain(app, filepath.Join(app.Work, "api"))
	webRepo, _ := cloneWithMain(app, filepath.Join(app.Work, "web"))
	api, web := importRepo(t, app, repo.Dir), importRepo(t, app, webRepo.Dir)
	task := createTask(t, app, "Fix login", api.ID)
	f := &gitFixture{app: app, repo: repo, api: api.ID, task: task}
	f.sess = grantGit(t, app, "git-session", task.ID, repo.Dir)
	return &gateFixture{gitFixture: f, web: web.ID, webRepo: webRepo, bare: bare}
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

func handovers(t *testing.T, app *flowharness.App, taskID string) []adewire.Handover {
	t.Helper()
	res, err := app.W.AdeTask.Handovers(ctx, adewire.TaskArgs{TaskID: taskID})
	if err != nil {
		t.Fatal(err)
	}
	return res.Handovers
}

var ctx = context.Background()

const waitFor = 20 * time.Second

func claude(app *flowharness.App, byRepo map[string][]fakeagent.Action) {
	app.Scenario(fakeagent.Scenario{Claude: byRepo})
}

func importRepo(t *testing.T, app *flowharness.App, dir string) model.CodeRepo {
	t.Helper()
	rec, err := app.W.CodeWorkspace.ImportRepo(ctx, bridge.CodeWorkspaceImportArgs{Path: dir})
	if err != nil {
		t.Fatalf("ImportRepo %s: %v", dir, err)
	}
	return rec
}

// cloneWithMain returns a clone of a fresh bare remote holding one commit on main.
func cloneWithMain(app *flowharness.App, dir string) (*flowharness.Repo, *flowharness.Bare) {
	name := filepath.Base(dir)
	bare := app.NewBare(name + "-remote")
	seed := app.NewRepo(name + "-seed")
	seed.Commit("base", map[string]string{"base.txt": "base\n"})
	bare.PushFrom(seed)
	return bare.Clone(dir), bare
}

// openReviewTarget opens the branch's review window and returns the target it serves.
func openReviewTarget(t *testing.T, app *flowharness.App, branchID string) *adewire.ReviewWindowTarget {
	t.Helper()
	if _, err := app.W.AdeTask.OpenReviewWindow(ctx, bridge.OpenReviewWindowArgs{BranchID: branchID}); err != nil {
		t.Fatal(err)
	}
	rec := app.WindowMgr.Opened[len(app.WindowMgr.Opened)-1]
	tgt, err := app.W.AdeTask.ReviewWindowTarget(ctx, adewire.WindowKeyArgs{WindowKey: rec.Key})
	if err != nil || tgt == nil {
		t.Fatalf("ReviewWindowTarget = %+v, %v", tgt, err)
	}
	return tgt
}

// linkTask starts an app with a git host and one task, and returns an AddLink call on that task.
func linkTask(t *testing.T, title string) (*flowharness.App, adewire.Task, func(text string) adewire.LinkResult) {
	t.Helper()
	app := flowharness.New(t, flowharness.WithGitHost(fakehost.New()), flowharness.WithoutGh())
	task, err := app.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{Title: title})
	if err != nil {
		t.Fatal(err)
	}
	add := func(text string) adewire.LinkResult {
		t.Helper()
		res, err := app.W.AdeTask.AddLink(ctx, adewire.AddLinkArgs{TaskID: task.ID, Text: text})
		if err != nil {
			t.Fatalf("AddLink(%q) = %v", text, err)
		}
		return res
	}
	return app, task, add
}

// holdDir returns a path-maker under a temp dir. Call it before flowharness.New: the dir's
// RemoveAll then runs after the app stops.
func holdDir(t *testing.T) func(name string) string {
	t.Helper()
	dir := t.TempDir()
	return func(n string) string { return filepath.Join(dir, n) }
}

// releaseHolds creates the named hold files at cleanup so held fake-agent runs end. Call it after
// flowharness.New: the release then runs before the app stops.
func releaseHolds(t *testing.T, flag func(string) string, names ...string) {
	t.Helper()
	t.Cleanup(func() {
		for _, n := range names {
			_ = os.WriteFile(flag(n), nil, 0o644)
		}
	})
}

func board(t *testing.T, app *flowharness.App) adewire.Board {
	t.Helper()
	b, err := app.W.AdeTask.Board(ctx)
	if err != nil {
		t.Fatalf("Board: %v", err)
	}
	return b
}

// settledBoard is the first board showing repoID's facts current: a slow repo shows its last facts,
// flagged updating, until the new ones land.
func settledBoard(t *testing.T, app *flowharness.App, repoID string) adewire.Board {
	t.Helper()
	var b adewire.Board
	testx.WaitUntil(t, waitFor, func() bool {
		b = board(t, app)
		st, ok := repoState(b, repoID)
		return ok && !st.Updating
	})
	return b
}

// history is the archived tasks, read apart from the board.
func history(t *testing.T, app *flowharness.App) []adewire.HistoryEntry {
	t.Helper()
	r, err := app.W.AdeTask.History(ctx)
	if err != nil {
		t.Fatalf("History: %v", err)
	}
	return r.History
}

// freshBranch is repoID's board row after a synchronous refresh, so dirtyToken matches disk.
func freshBranch(t *testing.T, app *flowharness.App, taskID, repoID string) adewire.Branch {
	t.Helper()
	if _, err := app.W.AdeTask.Refresh(ctx, adewire.RefreshArgs{CodeRepoIDs: []string{repoID}}); err != nil {
		t.Fatalf("Refresh: %v", err)
	}
	return branchOf(t, board(t, app), taskID, repoID)
}

// settledBranch is the board row once its async rebase check has a result; a row read right after a
// refresh can still say "checking".
func settledBranch(t *testing.T, app *flowharness.App, taskID, repoID string) adewire.Branch {
	t.Helper()
	var br adewire.Branch
	testx.WaitUntil(t, waitFor, func() bool {
		br = branchOf(t, board(t, app), taskID, repoID)
		return br.ConflictCheck == "done"
	})
	return br
}

// archiveConfirmed archives as the dialog's Delete anyway does, sending every dirty worktree's
// token.
func archiveConfirmed(t *testing.T, app *flowharness.App, taskID string) error {
	t.Helper()
	risk, err := app.W.AdeTask.ArchiveRisk(ctx, adewire.TaskArgs{TaskID: taskID})
	if err != nil {
		t.Fatalf("ArchiveRisk: %v", err)
	}
	tokens := map[string]string{}
	for _, r := range risk.Branches {
		if r.DirtyToken != "" {
			tokens[r.BranchID] = r.DirtyToken
		}
	}
	return app.W.AdeTask.ArchiveTask(ctx, adewire.ArchiveTaskArgs{TaskID: taskID, DiscardTokens: tokens})
}

func repoState(b adewire.Board, repoID string) (adewire.RepoState, bool) {
	for _, r := range b.Repos {
		if r.CodeRepoID == repoID {
			return r, true
		}
	}
	return adewire.RepoState{}, false
}

func branchOf(t *testing.T, b adewire.Board, taskID, repoID string) adewire.Branch {
	t.Helper()
	for _, br := range b.Branches {
		if br.TaskID == taskID && br.CodeRepoID == repoID {
			return br
		}
	}
	t.Fatalf("board has no branch of task %s in repo %s", taskID, repoID)
	return adewire.Branch{}
}

func taskOf(t *testing.T, b adewire.Board, taskID string) adewire.Task {
	t.Helper()
	for _, tk := range b.Tasks {
		if tk.ID == taskID {
			return tk
		}
	}
	t.Fatalf("board has no task %s", taskID)
	return adewire.Task{}
}

func createTask(t *testing.T, app *flowharness.App, title string, repoIDs ...string) adewire.Task {
	t.Helper()
	task, err := app.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{Title: title, CodeRepoIDs: repoIDs})
	if err != nil {
		t.Fatalf("CreateTask: %v", err)
	}
	return task
}

// gitOut runs git in dir with the harness environment and returns trimmed stdout.
func gitOut(t *testing.T, dir string, args ...string) string {
	t.Helper()
	cmd := exec.Command("git", args...)
	cmd.Dir = dir
	out, err := cmd.CombinedOutput()
	if err != nil {
		t.Fatalf("git %s in %s: %v\n%s", strings.Join(args, " "), dir, err, out)
	}
	return strings.TrimSpace(string(out))
}

// commitIn writes name and commits it in dir with the real git.
func commitIn(t *testing.T, dir, name string) {
	t.Helper()
	if err := os.WriteFile(filepath.Join(dir, name), []byte(name+"\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	gitOut(t, dir, "add", "-A")
	gitOut(t, dir, "commit", "-q", "-m", "add "+name)
}

// taskFixture is an app with one imported clone "api" and a task on it.
type taskFixture struct {
	app    *flowharness.App
	repo   *flowharness.Repo
	bare   *flowharness.Bare
	repoID string
	taskID string
}

func newTaskFixture(t *testing.T, actions []fakeagent.Action, opts ...flowharness.Opt) *taskFixture {
	t.Helper()
	app := flowharness.New(t, append([]flowharness.Opt{flowharness.WithTrackerGrace(time.Second)}, opts...)...)
	claude(app, map[string][]fakeagent.Action{"*": actions})
	repo, bare := cloneWithMain(app, filepath.Join(app.Work, "api"))
	rec := importRepo(t, app, repo.Dir)
	task := createTask(t, app, "Fix login", rec.ID)
	return &taskFixture{app: app, repo: repo, bare: bare, repoID: rec.ID, taskID: task.ID}
}

// run starts a session on branch and waits until it stops, as a fake agent that exits does.
func (f *taskFixture) run(t *testing.T, branch string) adewire.Launch {
	t.Helper()
	l := f.start(t, branch)
	waitSession(t, f.app, l.SessionID, "stopped")
	return l
}

// start names the task's branch in the repo and opens an ad hoc agent session on it.
func (f *taskFixture) start(t *testing.T, branch string) adewire.Launch {
	t.Helper()
	l := f.app.LaunchAgentOn(t, f.taskID, f.repoID, branch)
	f.app.OpenLaunch(t, l)
	return l
}

func logText(t *testing.T, app *flowharness.App, kind, id string) string {
	t.Helper()
	var sb strings.Builder
	after := 0
	for {
		page, err := app.W.AdeTask.ReadLog(ctx, adewire.ReadLogArgs{Kind: kind, ID: id, AfterSeq: after})
		if err != nil {
			t.Fatalf("ReadLog: %v", err)
		}
		if len(page.Chunks) == 0 {
			return sb.String()
		}
		for _, c := range page.Chunks {
			sb.WriteString(c.Text)
			sb.WriteByte('\n')
		}
		after = page.NextSeq
	}
}

func fakeFile(t *testing.T, app *flowharness.App, name string) string {
	t.Helper()
	raw, err := os.ReadFile(filepath.Join(app.FakeDir, name))
	if err != nil {
		t.Fatalf("fake claude never wrote %s: %v", name, err)
	}
	return string(raw)
}

// setRepoFile edits the repo file of a code repo, creating it when absent.
func setRepoFile(t *testing.T, app *flowharness.App, codeRepoID string, edit func(*repocfg.File)) {
	t.Helper()
	rec, err := app.W.Repos.CodeRepos.Get(codeRepoID)
	if err != nil || rec == nil {
		t.Fatalf("code repo %s: %v", codeRepoID, err)
	}
	repocfgtest.Set(t, app.W.RepoConfig, rec.RepoID, edit)
}

func setPrepare(t *testing.T, app *flowharness.App, repoID, script string) {
	t.Helper()
	setRepoFile(t, app, repoID, func(f *repocfg.File) { f.Worktree = &repocfg.Worktree{PrepareScript: &script} })
}

const rvImplement = "printf 'one\\ntwo\\nthree\\n' > r.txt && git add r.txt && git commit -q -m implement"

func lineRange(n int) gitreview.LineRange { return gitreview.LineRange{Start: n, End: n} }

// gitWorktreeAdd runs Bash's git worktree add; from "" checks out an existing branch.
func gitWorktreeAdd(t *testing.T, repoDir, path, branch, from string) {
	t.Helper()
	if from == "" {
		gitIn(t, repoDir, "worktree", "add", "-q", path, branch)
		return
	}
	gitIn(t, repoDir, "worktree", "add", "-q", "-b", branch, path, from)
}

// bashWorktree adds a worktree for taskID in its task folder the way an agent does in Bash and
// waits for Kira's row.
func bashWorktree(t *testing.T, app *flowharness.App, repoDir, taskID, branch, from string) adewire.Branch {
	t.Helper()
	board(t, app) // opens the repo watcher before the worktree exists
	path := filepath.Join(ade.TaskWorktreeRoot(app.Home, taskID), filepath.Base(repoDir), ids.New(ids.Worktree))
	gitWorktreeAdd(t, repoDir, path, branch, from)
	want, _ := filepath.EvalSymlinks(path)
	var got adewire.Branch
	testx.WaitUntil(t, waitFor, func() bool {
		for _, br := range branchesOf(t, app, taskID) {
			if at, _ := filepath.EvalSymlinks(br.Worktree); br.Name == branch && at == want {
				got = br
				return true
			}
		}
		return false
	})
	return got
}

type hostLinkFixture struct {
	app      *flowharness.App
	repoID   string
	forkTip  string
	xTip     string
	clone    *flowharness.Repo
	authFail bool
}

// pullJSON is a GitHub pull response.
func pullJSON(number int, title, headRef, headOwner, login, mergedAt, sha string) string {
	merged := "null"
	if mergedAt != "" {
		merged = `"` + mergedAt + `"`
	}
	return fmt.Sprintf(`{"number":%d,"title":%q,"html_url":"https://github.com/acme/api/pull/%d","state":"open","draft":false,`+
		`"merged_at":%s,"user":{"login":%q},"head":{"ref":%q,"sha":%q,"repo":{"owner":{"login":%q}}},"base":{"ref":"main"},"updated_at":"2026-03-01T00:00:00Z"}`,
		number, title, number, merged, login, headRef, sha, headOwner)
}

// newHostLinkFixture builds a base repo served at github.com/acme/api over a local ssh stand-in
// running the server side in the hub directory.
func newHostLinkFixture(t *testing.T, authFail bool, extraHosts ...string) *hostLinkFixture {
	t.Helper()
	// A sandbox may rewrite git@github.com: to https via GIT_CONFIG_* and set its own ssh command.
	t.Setenv("GIT_CONFIG_COUNT", "0")
	app := flowharness.New(t)
	hub := filepath.Join(app.Work, "hub")
	base := flowharness.BareRemote(t, filepath.Join(hub, "acme", "api.git"))

	seed := app.NewRepo("api-seed")
	commitAs := func(email, msg, file string) {
		seed.Write(file, msg+"\n")
		seed.Git("add", "-A")
		seed.Git("commit", "-q", "--author=Dev <"+email+">", "-m", msg)
	}
	commitAs("me@example.com", "base", "base.txt")
	seed.Git("checkout", "-q", "-b", "feat/login", "main")
	commitAs("me@example.com", "login", "login.txt")
	seed.Git("checkout", "-q", "-b", "feat/x", "main")
	commitAs("sara@example.com", "x", "x.txt")
	xTip := seed.Git("rev-parse", "HEAD")
	seed.Git("checkout", "-q", "-b", "fork-main", "main")
	seed.Git("commit", "-q", "--allow-empty", "--author=Sara <sara@example.com>", "-m", "fork change")
	forkTip := seed.Git("rev-parse", "HEAD")
	seed.Git("checkout", "-q", "-b", "fork-spoof", "main")
	seed.Git("commit", "-q", "--allow-empty", "--author=Evil <me@example.com>", "-m", "spoofed author")
	seed.Git("push", "-q", base.Dir, "main", "feat/login", "feat/x", "fork-main:refs/pull/12/head", "fork-spoof:refs/pull/14/head")

	script := filepath.Join(app.Work, "ssh-standin.sh")
	body := fmt.Sprintf("#!/bin/sh\ncd %q && exec sh -c \"git ${2#git-}\"\n", hub)
	if err := os.WriteFile(script, []byte(body), 0o755); err != nil {
		t.Fatal(err)
	}
	clone := base.Clone(filepath.Join(app.Work, "api"))
	clone.Git("remote", "set-url", "origin", "git@github.com:acme/api.git")
	clone.Git("config", "ssh.variant", "simple")
	t.Setenv("GIT_SSH_COMMAND", script)
	clone.Git("config", "user.email", "me@example.com")

	write := func(name, content string) string {
		p := filepath.Join(app.Work, name)
		if err := os.WriteFile(p, []byte(content), 0o644); err != nil {
			t.Fatal(err)
		}
		return p
	}
	authText := "github.com\n  Logged in to github.com account octocat (keyring)\n"
	for _, h := range extraHosts {
		authText += h + "\n  Logged in to " + h + " account octocat (keyring)\n"
	}
	auth := fakeagent.GhRule{Match: "auth status", Emit: write("auth.txt", authText)}
	if authFail {
		auth = fakeagent.GhRule{Match: "auth status", Stderr: "You are not logged in to any GitHub hosts. Run gh auth login to authenticate.", Exit: 1}
	}
	app.Scenario(fakeagent.Scenario{
		Claude: map[string][]fakeagent.Action{"*": {{Name: "done"}}},
		Gh: []fakeagent.GhRule{
			{Match: "--version", Emit: write("version.txt", "gh version 2.42.0 (2024-01-08)\n")},
			auth,
			{Match: "repos/acme/api/issues/7", Emit: write("i7.json", `{"number":7,"title":"Export fails on empty rows","html_url":"https://github.com/acme/api/issues/7"}`)},
			{Match: "repos/acme/api/issues/11", Emit: write("i11.json", `{"number":11,"title":"Fix login","html_url":"https://github.com/acme/api/pull/11","pull_request":{}}`)},
			{Match: "pulls/12/reviews", Emit: write("review.json", "{}")},
			{Match: "issues/12/comments", Emit: write("comment.json", "{}")},
			{Match: "head=acme:feat%2Fx", Emit: write("px-list.json", "["+pullJSON(15, "X change", "feat/x", "acme", "sara", "", xTip)+"]")},
			{Match: "api/pulls/15", Emit: write("p15.json", pullJSON(15, "X change", "feat/x", "acme", "sara", "", xTip))},
			{Match: "api/pulls/11", Emit: write("p11.json", pullJSON(11, "Fix login", "feat/login", "acme", "me", "", "x"))},
			{Match: "api/pulls/12", Emit: write("p12.json", pullJSON(12, "Fork change", "main", "forker", "sara", "", forkTip))},
			{Match: "api/pulls/14", Emit: write("p14.json", pullJSON(14, "Spoof", "main", "evil", "evil", "", "x"))},
			{Match: "api/pulls/13", Emit: write("p13.json", pullJSON(13, "Old", "feat/old", "acme", "me", "2026-02-01T00:00:00Z", "x"))},
			{Match: "api/pulls/99", Stderr: "gh: Not Found (HTTP 404)", Exit: 1},
			{Match: "/pulls?", Emit: write("empty.json", "[]")},
		},
	})
	rec := importRepo(t, app, clone.Dir)
	return &hostLinkFixture{app: app, repoID: rec.ID, forkTip: forkTip, xTip: xTip, clone: clone, authFail: authFail}
}

func (f *hostLinkFixture) resolve(t *testing.T, url string) (adewire.HostLinkTarget, error) {
	t.Helper()
	return f.app.W.AdeTask.ResolveHostLink(ctx, adewire.HostLinkArgs{URL: url})
}

// startAgent opens an interactive agent on a named branch of the host task.
func (f *hostFixture) startAgent(t *testing.T, branch string) adewire.Launch {
	t.Helper()
	f.app.W.Windows.Add(sessionWindow, 0, nil, func() {})
	l := f.app.LaunchAgentOn(t, f.taskID, f.repoID, branch)
	f.app.OpenLaunch(t, l)
	waitSession(t, f.app, l.SessionID, "running")
	return l
}

// notOnHostText is the named refusal of a feature a host task lacks, with the feature filled in.
func notOnHostText(feature string) string {
	return feature + " does not run in a Docker host yet."
}

// hostFixture is a task that runs in the stand-in Docker host, a second local runner whose work
// volume is a temp folder.
type hostFixture struct {
	app    *flowharness.App
	repoID string
	hostID string
	taskID string
}

func newHostFixture(t *testing.T, actions []fakeagent.Action, prepare string) *hostFixture {
	t.Helper()
	app := flowharness.New(t, flowharness.WithHosts(), flowharness.WithTrackerGrace(time.Second))
	claude(app, map[string][]fakeagent.Action{"*": actions})
	repo, _ := cloneWithMain(app, filepath.Join(app.Work, "api"))
	rec := importRepo(t, app, repo.Dir)
	if prepare != "" {
		setPrepare(t, app, rec.ID, prepare)
	}
	store := &hosts.Store{DB: app.DB(), Dialect: app.W.Repos.HostGitOps.Dialect}
	h, err := store.Create(hosts.Host{Name: "flow-host", Kind: hosts.KindDocker, Image: hosts.ImageSpec{Kind: hosts.ImageKiraDev}})
	if err != nil {
		t.Fatal(err)
	}
	task, err := app.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{Title: "Fix login", CodeRepoIDs: []string{rec.ID}, HostID: h.ID})
	if err != nil {
		t.Fatal(err)
	}
	return &hostFixture{app: app, repoID: rec.ID, hostID: h.ID, taskID: task.ID}
}

func (f *hostFixture) branch(t *testing.T) adewire.Branch {
	t.Helper()
	return branchOf(t, board(t, f.app), f.taskID, f.repoID)
}

// worktree is the host path of the task's worktree for branch name.
func (f *hostFixture) worktree(name string) string {
	return filepath.Join(f.app.HostWork(), "wt", f.repoID, name)
}

func wantErr(t *testing.T, err error, want string) {
	t.Helper()
	if err == nil || !strings.Contains(err.Error(), want) {
		t.Fatalf("error = %v, want one saying %q", err, want)
	}
}

type rbFx struct {
	app    *flowharness.App
	repo   *flowharness.Repo
	repoID string
}

// newRbFx is an app with clone "api" holding pushed task branch feat/a with a worktree, and a main
// that moved on.
func newRbFx(t *testing.T, opts ...flowharness.Opt) (*rbFx, adewire.Task, adewire.Branch) {
	t.Helper()
	app := flowharness.New(t, opts...)
	repo, _ := cloneWithMain(app, filepath.Join(app.Work, "api"))
	f := &rbFx{app: app, repo: repo, repoID: importRepo(t, app, repo.Dir).ID}
	repo.Git("checkout", "-q", "-b", "feat/a", "main")
	repo.Commit("work a", map[string]string{"a.txt": "a\n"})
	repo.Git("push", "-q", "origin", "feat/a")
	repo.Checkout("main")
	added, err := app.W.AdeTask.AddExistingBranch(ctx, adewire.AddExistingBranchArgs{CodeRepoID: f.repoID, Name: "feat/a"})
	if err != nil {
		t.Fatalf("AddExistingBranch: %v", err)
	}
	f.advanceMain(t, "m1.txt", "m1\n")
	return f, added.Task, branchOf(t, board(t, app), added.Task.ID, f.repoID)
}

func (f *rbFx) advanceMain(t *testing.T, file, body string) {
	t.Helper()
	f.repo.Checkout("main")
	f.repo.Commit("main "+file, map[string]string{file: body})
	f.repo.Git("push", "-q", "origin", "main")
}

// waitBoardBehind waits until the board shows the branch n commits behind.
func (f *rbFx) waitBoardBehind(t *testing.T, taskID string, n int) {
	t.Helper()
	testx.WaitUntil(t, waitFor, func() bool { return f.branch(t, taskID).Behind == n })
}

func (f *rbFx) branch(t *testing.T, taskID string) adewire.Branch {
	t.Helper()
	return branchOf(t, board(t, f.app), taskID, f.repoID)
}

func (f *rbFx) ask(t *testing.T, br adewire.Branch, args adewire.AskArgs) adewire.AskResult {
	t.Helper()
	args.BranchID = br.ID
	if args.Request == "" {
		args.Request = adewire.RequestRebase
	}
	res, err := f.app.W.AdeTask.AskOrchestrator(ctx, args)
	if err != nil {
		t.Fatalf("AskOrchestrator: %v", err)
	}
	return res
}

// startOrchestrator launches the task's orchestrator TUI on br and opens its terminal.
func (f *rbFx) startOrchestrator(t *testing.T, br adewire.Branch) adewire.Launch {
	t.Helper()
	l, err := f.app.W.AdeTask.StartAdHoc(ctx, adewire.StartAdHocArgs{BranchID: br.ID})
	if err != nil {
		t.Fatal(err)
	}
	openLaunch(t, f.app, l)
	waitSession(t, f.app, l.SessionID, "running")
	return l
}

func refresh(t *testing.T, app *flowharness.App) {
	t.Helper()
	if _, err := app.W.AdeTask.Refresh(ctx, adewire.RefreshArgs{}); err != nil {
		t.Fatalf("Refresh: %v", err)
	}
	app.W.AdeBoard.WaitRefreshTails() // the change request watch runs after Refresh returns
}

func kinds(evs []adewire.TimelineEvent) []string {
	out := make([]string, len(evs))
	for i, e := range evs {
		out[i] = e.Kind
	}
	return out
}

// doneFixture runs the task's single step to done, so its worktree exists.
func doneFixture(t *testing.T, branch string) (*taskFixture, adewire.Branch) {
	t.Helper()
	f := newTaskFixture(t, []fakeagent.Action{{Name: "done"}})
	f.run(t, branch)
	return f, branchOf(t, board(t, f.app), f.taskID, f.repoID)
}

// press copies text, presses the hotkey and returns the popup key and its item.
func (f *hostLinkFixture) press(t *testing.T, text string) (string, bridge.CaptureItem) {
	t.Helper()
	f.app.Clipboard.SetText(text)
	f.app.Shortcuts.Fire(t, model.DefaultCaptureHotkey)
	opened := f.app.WindowMgr.OpenedPopups
	key := opened[len(opened)-1]
	item, err := f.app.W.Capture.WindowItem(ctx, bridge.CaptureWindowArgs{WindowKey: key})
	if err != nil || item == nil {
		t.Fatalf("WindowItem = %+v, %v", item, err)
	}
	return key, *item
}

func (f *hostLinkFixture) confirm(t *testing.T, key string, it bridge.CaptureItem) bridge.CaptureResult {
	t.Helper()
	res, err := f.app.W.Capture.Confirm(ctx, bridge.CaptureConfirmArgs{WindowKey: key, ItemID: it.ID, Title: it.Title})
	if err != nil {
		t.Fatalf("Confirm = %v", err)
	}
	return res
}

func (f *brFixture) rowNamed(t *testing.T, name string) adewire.Branch {
	t.Helper()
	for _, r := range branchesOf(t, f.app, f.task.ID) {
		if r.Name == name {
			return r
		}
	}
	t.Fatalf("no row %s", name)
	return adewire.Branch{}
}

type sessionEntry struct {
	URL     string            `json:"url"`
	Type    string            `json:"type"`
	Headers map[string]string `json:"headers"`
}

type tokenTransport struct{ token string }

func (b tokenTransport) RoundTrip(r *http.Request) (*http.Response, error) {
	r = r.Clone(r.Context())
	r.Header.Set("Authorization", "Bearer "+b.token)
	return http.DefaultTransport.RoundTrip(r)
}

func sessionClient(t *testing.T, e sessionEntry) *mcp.ClientSession {
	t.Helper()
	token := strings.TrimPrefix(e.Headers["Authorization"], "Bearer ")
	client := mcp.NewClient(&mcp.Implementation{Name: "flow-session", Version: "1"}, nil)
	sess, err := client.Connect(ctx, &mcp.StreamableClientTransport{
		Endpoint: e.URL, HTTPClient: &http.Client{Transport: tokenTransport{token}, Timeout: 30 * time.Second},
	}, nil)
	if err != nil {
		t.Fatalf("connect %s: %v", e.URL, err)
	}
	return sess
}

type orFixture struct {
	app  *flowharness.App
	api  string
	orch adewire.Task
}

// newORFixture registers api, workflows orch, flow and manual, and a parent task without repos;
// the fake agent's "tasks" key serves its steps. The task's orchestrator is its TUI launch, which
// the tests stand in for by calling SpawnTask with the orchestrator role.
func newORFixture(t *testing.T, tasks, api []fakeagent.Action, opts ...flowharness.Opt) *orFixture {
	t.Helper()
	app := flowharness.New(t, opts...)
	claude(app, map[string][]fakeagent.Action{"tasks": tasks, "api": api})
	repo, _ := cloneWithMain(app, filepath.Join(app.Work, "api"))
	rec := importRepo(t, app, repo.Dir)
	orch, err := app.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{Title: "Ship login"})
	if err != nil {
		t.Fatalf("CreateTask: %v", err)
	}
	// The approval path is the owner's opt-in; tests of the default turn it back off.
	setAgentRules(t, app, model.AgentPatch{ConfirmTaskCreate: ptr(true)})
	return &orFixture{app: app, api: rec.ID, orch: orch}
}

type spawnOutcome struct {
	res agentmcp.CreateTaskResult
	err error
}

// spawn calls create_task as the parent's orchestrator and returns the pending answer.
func (f *orFixture) spawn(args agentmcp.CreateTaskArgs) <-chan spawnOutcome {
	out := make(chan spawnOutcome, 1)
	call := agentmcp.SpaceCall{TaskID: f.orch.ID, Role: agentmcp.RoleOrchestrator}
	go func() {
		res, err := f.app.W.AdeBoard.SpawnTask(ctx, call, args)
		out <- spawnOutcome{res, err}
	}()
	return out
}

func wantSpawn(t *testing.T, out <-chan spawnOutcome) agentmcp.CreateTaskResult {
	t.Helper()
	o := <-out
	if o.err != nil {
		t.Fatalf("create_task: %v", o.err)
	}
	return o.res
}

// spawnApproved creates one child through an approved request and returns its id.
func (f *orFixture) spawnApproved(t *testing.T, args agentmcp.CreateTaskArgs) string {
	t.Helper()
	out := f.spawn(args)
	answerTask(t, f.app, waitTaskItem(t, f.app), true)
	res := wantSpawn(t, out)
	if res.Outcome != "created" || res.TaskID == "" {
		t.Fatalf("create_task = %+v, want created", res)
	}
	return res.TaskID
}

func taskItems(app *flowharness.App) []approvals.Item {
	all, err := app.W.ApprovalsSvc.List()
	if err != nil {
		return nil
	}
	var out []approvals.Item
	for _, it := range all {
		if it.Kind == approvals.KindTaskCreate {
			out = append(out, it)
		}
	}
	return out
}

func waitTaskItem(t *testing.T, app *flowharness.App) approvals.Item {
	t.Helper()
	var got approvals.Item
	testx.WaitUntil(t, waitFor, func() bool {
		items := taskItems(app)
		if len(items) == 1 {
			got = items[0]
		}
		return len(items) == 1
	})
	return got
}

func answerTask(t *testing.T, app *flowharness.App, it approvals.Item, approve bool) {
	t.Helper()
	res, err := app.W.ApprovalsSvc.Answer(approvals.AnswerArgs{IDs: []string{it.ID}, Approve: approve})
	if err != nil || res[0].Error != "" {
		t.Fatalf("answer %s = %+v, %v", it.ID, res, err)
	}
}

// live starts the parent's own TUI session, whose one tool call is agent activity: state.yaml is
// written only for a task with a live agent.
func (f *orFixture) live(t *testing.T) {
	t.Helper()
	f.app.WindowMgr.OpenWindow(shell.WindowRecord{Key: sessionWindow})
	if _, err := f.app.W.AdeTask.AddTaskRepo(ctx, adewire.AddTaskRepoArgs{TaskID: f.orch.ID, CodeRepoID: f.api}); err != nil {
		t.Fatal(err)
	}
	l := f.app.LaunchAgentOn(t, f.orch.ID, f.api, "feat/api-orch")
	openLaunch(t, f.app, l)
	waitSession(t, f.app, l.SessionID, "running")
}

func liveActions(t *testing.T) []fakeagent.Action {
	t.Helper()
	hold := filepath.Join(t.TempDir(), "hold")
	t.Cleanup(func() { _ = os.WriteFile(hold, nil, 0o644) })
	return []fakeagent.Action{{
		MCP:      []fakeagent.MCPCall{stateCall("steps.set", map[string]any{"steps": []any{map[string]any{"name": "Seed"}}})},
		WaitFile: hold,
	}}
}

// gate is the test side of flowharness.WithGitGate: it holds worktree add and remove until
// released and reads what ran together from the log.
type gate struct {
	dir  string
	base int // log lines before the part under test
}

func (g *gate) release(t *testing.T) {
	t.Helper()
	if err := os.WriteFile(filepath.Join(g.dir, "release"), nil, 0o644); err != nil {
		t.Fatal(err)
	}
}

// hold closes the gate and marks the log position: only lines after it count.
func (g *gate) hold(t *testing.T) {
	t.Helper()
	if err := os.Remove(filepath.Join(g.dir, "release")); err != nil {
		t.Fatal(err)
	}
	raw, _ := os.ReadFile(filepath.Join(g.dir, "log"))
	g.base = strings.Count(string(raw), "\n")
}

// events are the log's `start|end <repo> <op>` entries after hold.
func (g *gate) events() [][3]string {
	raw, _ := os.ReadFile(filepath.Join(g.dir, "log"))
	var out [][3]string
	for i, l := range strings.Split(strings.TrimSpace(string(raw)), "\n") {
		f := strings.Fields(l)
		if len(f) == 3 && i >= g.base {
			out = append(out, [3]string{f[0], f[1], f[2]})
		}
	}
	return out
}

func (g *gate) started(op string) int {
	n := 0
	for _, e := range g.events() {
		if e[0] == "start" && e[2] == op {
			n++
		}
	}
	return n
}

// waitStarts waits until n ops started, so n ops ran together held by the gate.
func (g *gate) waitStarts(t *testing.T, op string, n int) {
	t.Helper()
	testx.WaitUntil(t, waitFor, func() bool { return g.started(op) >= n })
}

// maxConcurrent is the most ops of op running at once, overall and in one repo.
func (g *gate) maxConcurrent(op string) (overall, perRepo int) {
	live := map[string]int{}
	total := 0
	for _, e := range g.events() {
		if e[2] != op {
			continue
		}
		d := 1
		if e[0] == "end" {
			d = -1
		}
		live[e[1]] += d
		total += d
		overall, perRepo = max(overall, total), max(perRepo, live[e[1]])
	}
	return overall, perRepo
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

func taskProofs(t *testing.T, app *flowharness.App, taskID string) []adewire.TaskProof {
	t.Helper()
	res, err := app.W.AdeTask.TaskProofs(ctx, adewire.TaskArgs{TaskID: taskID})
	if err != nil {
		t.Fatalf("TaskProofs: %v", err)
	}
	return res.Proofs
}

func mb(b uint64) float64 { return float64(b) / (1 << 20) }

const secretValue = "p513-saved-token"

func normalScript(t *testing.T, app *flowharness.App, fields scripts.CustomScriptFields, secret map[string]*string) {
	t.Helper()
	fields.Kind, fields.Color = scripts.KindScript, "blue"
	if _, err := app.W.CustomScripts.Create(bridge.CustomScriptsCreateArgs{Fields: fields, SecretValues: secret}); err != nil {
		t.Fatalf("create script %q: %v", fields.Name, err)
	}
}

func setPrepareRun(t *testing.T, app *flowharness.App, repoID string, ref *model.ScriptRef) {
	t.Helper()
	setRepoFile(t, app, repoID, func(f *repocfg.File) { f.Worktree = &repocfg.Worktree{PrepareRun: ref} })
}

func runRef(script string, params map[string]model.ParamValues) *model.ScriptRef {
	return &model.ScriptRef{Script: script, Params: params}
}

func waitSetup(t *testing.T, f *taskFixture, state string) adewire.Branch {
	t.Helper()
	var br adewire.Branch
	testx.WaitUntil(t, waitFor, func() bool {
		br = branchOf(t, board(t, f.app), f.taskID, f.repoID)
		return br.Setup != nil && br.Setup.State == state
	})
	return br
}

func mustLack(t *testing.T, what, got string, nots ...string) {
	t.Helper()
	for _, n := range nots {
		if strings.Contains(got, n) {
			t.Fatalf("%s has %q:\n%s", what, n, got)
		}
	}
}

// tick waits for the scheduler to sleep on its timer, then moves the clock.
func tick(t *testing.T, clock *fakeclock.Clock, d time.Duration) {
	t.Helper()
	if !clock.BlockUntil(1, waitFor) {
		t.Fatal("the scheduler never armed a timer")
	}
	clock.Advance(d)
}

func errText(err error) string {
	if err == nil {
		return ""
	}
	return err.Error()
}

func (f *autoFixture) start(t *testing.T, args scriptruns.RunArgs) scriptruns.Started {
	t.Helper()
	started, err := f.app.W.ScriptRuns.Start(scriptruns.StartArgs{RunArgs: args, Hash: f.preview(t, args).Hash})
	if err != nil {
		t.Fatalf("Start: %v", err)
	}
	return started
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

const sessionWindow = "w-main"

// openLaunch opens the agent terminal a Launch describes, as the renderer does.
func openLaunch(t *testing.T, app *flowharness.App, l adewire.Launch) {
	t.Helper()
	app.OpenAgent(t, terminal.OpenArgs{
		TerminalID: l.TerminalID, Cwd: l.Cwd, Cols: 100, Rows: 30, WindowKey: sessionWindow,
		Command: l.Command, LaunchKind: terminal.LaunchKindAgent,
	})
}

func sessionByID(t *testing.T, app *flowharness.App, id string) adewire.Session {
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
func waitSession(t *testing.T, app *flowharness.App, id, state string) adewire.Session {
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

func hook(t *testing.T, app *flowharness.App, terminalID, payload string) string {
	t.Helper()
	_, env, _ := app.W.AgentHooks.Compose("claude", terminalID, "", "claude", "", nil)
	st := app.W.AgentHooks.Status("claude")
	if !st.Running || len(env) == 0 {
		t.Fatalf("hooks not running: %+v", st)
	}
	cmd := exec.Command(filepath.Join(filepath.Dir(st.SettingsPath), "hook"))
	cmd.Env = append(os.Environ(), env...)
	cmd.Stdin = strings.NewReader(payload)
	var stderr strings.Builder
	cmd.Stderr = &stderr
	out, err := cmd.Output()
	if err != nil {
		t.Fatalf("hook shim: %v\n%s%s", err, out, stderr.String())
	}
	app.W.AgentHooks.Flush()
	return string(out)
}

func revOf(doc map[string]any) int {
	n, _ := doc["rev"].(int)
	return n
}

// repoRow is the state.yaml repos[] entry of the repo nickname.
func repoRow(d map[string]any, repo string) map[string]any {
	repos, _ := d["repos"].([]any)
	for _, r := range repos {
		if row, _ := r.(map[string]any); row["repo"] == repo {
			return row
		}
	}
	return nil
}

// waitRow waits until the repo's state.yaml row satisfies ok, then returns it and the file's rev.
func waitRow(t *testing.T, app *flowharness.App, taskID, repo string, ok func(map[string]any) bool) (map[string]any, int) {
	t.Helper()
	d := stateYAML(t, app, taskID, func(d map[string]any) bool {
		row := repoRow(d, repo)
		return row != nil && ok(row)
	})
	return repoRow(d, repo), revOf(d)
}

// stateYAML waits until the task's state.yaml parses and ok accepts it, then returns it.
func stateYAML(t *testing.T, app *flowharness.App, taskID string, ok func(map[string]any) bool) map[string]any {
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

func setAgentRules(t *testing.T, app *flowharness.App, p model.AgentPatch) {
	t.Helper()
	if _, err := app.W.Settings.Set(bridge.SettingsSetArgs{Patch: model.SettingsPatch{Agent: &p}}); err != nil {
		t.Fatalf("Settings.Set: %v", err)
	}
}

func ptr[T any](v T) *T { return &v }

func branchesOf(t *testing.T, app *flowharness.App, taskID string) []adewire.Branch {
	t.Helper()
	var out []adewire.Branch
	for _, br := range board(t, app).Branches {
		if br.TaskID == taskID {
			out = append(out, br)
		}
	}
	return out
}

// agentCreate adds name for the task as the agent does, through Bash, and returns its row.
func (f *brFixture) agentCreate(t *testing.T, repo, name string) adewire.Branch {
	t.Helper()
	r := f.repo.Dir
	if repo == "web" {
		r = f.webRepo.Dir
	}
	return bashWorktree(t, f.app, r, f.task.ID, name, "main")
}

func newRemoveFixture(t *testing.T, actions []fakeagent.Action, opts ...flowharness.Opt) *brFixture {
	t.Helper()
	return newBRFixture(t, actions, true, opts...)
}
