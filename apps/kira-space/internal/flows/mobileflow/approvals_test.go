package mobileflow_test

import (
	"context"
	"encoding/json"
	"fmt"
	"net/http"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/execrules"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/agentmcp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/approvals"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/connections"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/prompts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/repocfg"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
	"github.com/kirathecat/kira-studio/internal/flowtest"
	"github.com/kirathecat/kira-studio/internal/testx"
	"github.com/modelcontextprotocol/go-sdk/mcp"
)

// phone approvals. Contract mobile-approvals: tests/mobile/approvals.spec.ts and
// tests/ui/ade-mobile-approval.spec.ts read these.

const approvalsScenario = "mobile-approvals"

var apItemMask = flowtest.Mask("createdAt", "expiresAt", "parentTaskId", "codeRepoId")

type apOutcome struct {
	res agentmcp.CreateTaskResult
	err error
}

// apSpawn calls create_task as the parent's orchestrator; the answer arrives once approved.
func apSpawn(t *testing.T, app *wireapp.App, parentID, title string) <-chan apOutcome {
	t.Helper()
	tools := orchestratorTools(t, app, parentID)
	callCtx, cancel := context.WithCancel(ctx)
	// Before the client closes: Close waits for a call still unanswered.
	t.Cleanup(cancel)
	out := make(chan apOutcome, 1)
	args := agentmcp.CreateTaskArgs{Title: title, Workflow: "manual", Brief: "Wire the login form to the API.\n\nHand back the endpoint list."}
	go func() {
		var res agentmcp.CreateTaskResult
		err := callTool(callCtx, tools, "create_task", args, &res)
		out <- apOutcome{res, err}
	}()
	return out
}

func apWant(t *testing.T, out <-chan apOutcome) agentmcp.CreateTaskResult {
	t.Helper()
	select {
	case o := <-out:
		if o.err != nil {
			t.Fatalf("create_task: %v", o.err)
		}
		return o.res
	case <-time.After(waitFor):
		t.Fatal("create_task did not answer")
	}
	return agentmcp.CreateTaskResult{}
}

func apPending(out <-chan apOutcome) bool {
	select {
	case <-out:
		return false
	default:
		return true
	}
}

func apTaskItem(t *testing.T, app *wireapp.App, title string) approvals.Item {
	t.Helper()
	var got approvals.Item
	testx.WaitUntil(t, waitFor, func() bool {
		all, err := app.W.ApprovalsSvc.List()
		if err != nil {
			t.Fatal(err)
		}
		for _, it := range all {
			if it.Kind == approvals.KindTaskCreate && it.Target.Name == title {
				got = it
				return true
			}
		}
		return false
	})
	return got
}

func apIDs(items []approvals.Item) []string {
	out := make([]string, 0, len(items))
	for _, it := range items {
		out = append(out, it.ID)
	}
	slices.Sort(out)
	return out
}

func apListed(t *testing.T, app *wireapp.App, id string) bool {
	t.Helper()
	all, err := app.W.ApprovalsSvc.List()
	if err != nil {
		t.Fatal(err)
	}
	for _, it := range all {
		if it.ID == id {
			return true
		}
	}
	return false
}

func cwdSet(v any) bool {
	switch x := v.(type) {
	case map[string]any:
		if s, ok := x["cwd"]; ok && s != "" {
			return true
		}
		for _, c := range x {
			if cwdSet(c) {
				return true
			}
		}
	case []any:
		for _, c := range x {
			if cwdSet(c) {
				return true
			}
		}
	}
	return false
}

func apAnswer(t *testing.T, p *phone, ids []string, approve bool) (reply, []approvals.Result) {
	t.Helper()
	r := p.post("/api/approvals/answer", map[string]any{"ids": ids, "approve": approve})
	var res []approvals.Result
	if r.Status == http.StatusOK {
		r.json(t, &res)
	}
	return r, res
}

// orchestratorTools is an agent MCP client with the token of the task's orchestrator.
func orchestratorTools(t *testing.T, app *wireapp.App, taskID string) *mcp.ClientSession {
	t.Helper()
	grant, err := app.Test.AgentGrant(ctx, testseam.AgentGrantArgs{
		TaskID: taskID, Space: true, Spawn: true, ConfirmCreate: true, Role: agentmcp.RoleOrchestrator,
	})
	if err != nil {
		t.Fatalf("AgentGrant: %v", err)
	}
	return app.AgentTools(grant)
}

// callTool calls one MCP tool and decodes its structured reply into out.
func callTool(ctx context.Context, tools *mcp.ClientSession, name string, args, out any) error {
	res, err := tools.CallTool(ctx, &mcp.CallToolParams{Name: name, Arguments: args})
	if err != nil {
		return err
	}
	raw, err := json.Marshal(res.StructuredContent)
	if err != nil {
		return err
	}
	if res.IsError {
		text, _ := json.Marshal(res.Content)
		return fmt.Errorf("%s: %s", name, text)
	}
	return json.Unmarshal(raw, out)
}

// studioRequests raises one db.query and one exec.run approval as an agent of the desktop does,
// and returns their ids. Both stay pending until the test ends.
func studioRequests(t *testing.T, app *wireapp.App) (dbID, execID string) {
	t.Helper()
	dbPath := filepath.Join(t.TempDir(), "studio.db")
	if err := os.WriteFile(dbPath, nil, 0o600); err != nil {
		t.Fatal(err)
	}
	conn, err := app.W.Connections.Create(connections.Input{ConnectionFields: model.ConnectionFields{
		Name: "studio db", Kind: "sqlite", Color: "teal", Mode: "fields", Database: &dbPath, Options: map[string]any{},
		McpEnabled: true, McpReadMode: "prompt", McpWriteMode: "deny", McpDdlMode: "deny",
	}})
	if err != nil {
		t.Fatal(err)
	}
	if st, err := app.W.DbMcp.SetEnabled(bridge.DbMcpSetEnabledArgs{Enabled: true}); err != nil || !st.Running {
		t.Fatalf("DbMcp.SetEnabled = %+v, %v", st, err)
	}
	on := true
	askCurl := []execrules.Rule{{Action: "ask", Tool: "curl", Verbs: []string{"*"}, Targets: []string{"*"}, Effects: []string{"*"}}}
	exec := model.DbMcpPatch{ExecTool: &on, ExecRules: &askCurl}
	if _, err := app.W.Settings.Set(bridge.SettingsSetArgs{Patch: model.SettingsPatch{DbMcp: &exec}}); err != nil {
		t.Fatal(err)
	}
	grant, err := app.Test.DbMcpGrant(ctx, testseam.DbMcpGrantArgs{SessionID: "studio", Cwd: app.Work})
	if err != nil {
		t.Fatalf("DbMcpGrant: %v", err)
	}
	tools := app.DbTools(grant)
	callCtx, cancel := context.WithCancel(ctx)
	var wg sync.WaitGroup
	t.Cleanup(func() {
		cancel()
		wg.Wait()
	})
	for _, call := range []*mcp.CallToolParams{
		{Name: "run_query", Arguments: map[string]any{"connectionId": conn.ID, "sql": "select 1", "path": "", "mode": "read"}},
		{Name: "exec", Arguments: map[string]any{"command": "curl -X GET 'http://127.0.0.1:9/'", "intent": "flow test", "effect": "read"}},
	} {
		wg.Add(1)
		go func() {
			defer wg.Done()
			_, _ = tools.CallTool(callCtx, call)
		}()
	}
	testx.WaitUntil(t, waitFor, func() bool {
		all, err := app.W.ApprovalsSvc.List()
		if err != nil {
			t.Fatal(err)
		}
		for _, it := range all {
			switch it.Kind {
			case approvals.KindDbQuery:
				dbID = it.ID
			case approvals.KindExecRun:
				execID = it.ID
			}
		}
		return dbID != "" && execID != ""
	})
	return dbID, execID
}

// ownerRules turns on the task.create approval Kira no longer raises by default.
func ownerRules(t *testing.T, app *wireapp.App) {
	t.Helper()
	on := true
	p := model.AgentPatch{ConfirmTaskCreate: &on}
	if _, err := app.W.Settings.Set(bridge.SettingsSetArgs{Patch: model.SettingsPatch{Agent: &p}}); err != nil {
		t.Fatalf("Settings.Set: %v", err)
	}
}

func TestPhoneApprovals(t *testing.T) {
	app := wireapp.New(t, wireapp.WithMobileClock(time.Now()))
	ownerRules(t, app)
	orch, err := app.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{Title: "Ship login"})
	if err != nil {
		t.Fatal(err)
	}

	st := serve(t, app)
	p := newPhone(t, st.AppURL)
	deviceID := p.pair(app, "Ana's phone")
	setAgent := func(on bool) {
		t.Helper()
		if err := app.W.Mobile.SetDevicePermissions(bridge.MobileDevicePermissionsArgs{ID: deviceID, AgentInput: on}); err != nil {
			t.Fatal(err)
		}
	}
	setAgent(true)
	if _, err := app.W.Mobile.SetAgentInputEnabled(bridge.MobileSetAgentInputArgs{Enabled: true}); err != nil {
		t.Fatal(err)
	}
	call1 := apSpawn(t, app, orch.ID, "API login")
	taskItem := apTaskItem(t, app, "API login")

	// Studio items (db query, curl exec) stay on the desktop.
	dbID, execID := studioRequests(t, app)

	r := p.get("/api/approvals")
	if r.Status != http.StatusOK {
		t.Fatalf("GET /api/approvals = %d %s", r.Status, r.Body)
	}
	var listed []approvals.Item
	r.json(t, &listed)
	if got, want := apIDs(listed), []string{taskItem.ID}; !slices.Equal(got, want) {
		t.Fatalf("phone approvals = %v, want %v", got, want)
	}
	// origin.cwd stays empty: the item schema requires the key.
	if cwdSet(r.raw(t)) || strings.Contains(string(r.Body), app.Work) {
		t.Fatalf("phone approvals leak a path: %s", r.Body)
	}
	app.Contract(t, approvalsScenario, "http:GET /api/approvals#pending", r.raw(t), apItemMask)

	// Phone Approve unblocks the agent's call; desktop and phone follow.
	stream := p.events()
	mark := app.Events.Mark()
	r, res := apAnswer(t, p, []string{taskItem.ID}, true)
	if r.Status != http.StatusOK || len(res) != 1 || res[0].Error != "" {
		t.Fatalf("approve = %d %s", r.Status, r.Body)
	}
	app.Contract(t, approvalsScenario, "http:POST /api/approvals/answer#approved", r.raw(t))
	created := apWant(t, call1)
	if created.Outcome != "created" || created.TaskID == "" {
		t.Fatalf("result 1 = %+v, want created", created)
	}
	childID := created.TaskID
	// The board is read while the second call waits.
	call2 := apSpawn(t, app, orch.ID, "Denied one")
	denied := apTaskItem(t, app, "Denied one")
	b, err := app.W.AdeTask.Board(ctx)
	if err != nil {
		t.Fatal(err)
	}
	var child *adewire.Task
	var children int
	for i, tk := range b.Tasks {
		if tk.ParentID == orch.ID {
			children++
		}
		if tk.ID == childID {
			child = &b.Tasks[i]
		}
	}
	if child == nil || child.ParentID != orch.ID || child.Title != "API login" || children != 1 {
		t.Fatalf("board child = %+v (%d children), want API login under the orchestrator", child, children)
	}
	app.Contract(t, approvalsScenario, "AdeTaskService.Board#afterPhoneApprove", b, flowtest.Mask("id", "taskId", "runId", "branchId", "sessionId", "startedAt", "finishedAt", "exitCode",
		"createdAt", "updatedAt", "addedAt", "repliedAt", "sentAt", "attempt", "parentId", "branchIds", "fromTaskId", "codeRepoId"))
	if apListed(t, app, taskItem.ID) {
		t.Fatalf("item %s is still pending on the desktop", taskItem.ID)
	}
	testx.WaitUntil(t, waitFor, func() bool {
		all, err := app.W.PromptsSvc.List()
		if err != nil {
			t.Fatal(err)
		}
		return !slices.ContainsFunc(all, func(pr prompts.Routed) bool { return pr.Kind == prompts.KindApproval && pr.Ref == taskItem.ID })
	})
	// After the answer, the desktop's push lists only the test's items or later calls.
	ev := app.Events.WaitAfter(t, mark, "kira:approvals:changed", func(e flowtest.Event) bool {
		var items []approvals.Item
		e.Decode(t, &items)
		return !slices.ContainsFunc(items, func(it approvals.Item) bool { return it.ID == taskItem.ID })
	}, waitFor)
	var rest []approvals.Item
	var pushed []approvals.Item
	ev.Decode(t, &pushed)
	for _, it := range pushed {
		if it.ID != dbID && it.ID != execID && it.Target.Name != "Denied one" {
			rest = append(rest, it)
		}
	}
	app.Contract(t, approvalsScenario, "event:kira:approvals:changed#afterPhoneApprove", append([]approvals.Item{}, rest...), apItemMask)
	var frame []approvals.Item
	for {
		f := stream.wait(t, "kira:approvals:changed", waitFor)
		var items []approvals.Item
		if err := json.Unmarshal([]byte(f.Data), &items); err != nil {
			t.Fatalf("frame %q: %v", f.Data, err)
		}
		if !slices.ContainsFunc(items, func(it approvals.Item) bool { return it.ID == taskItem.ID }) {
			frame = items
			if cwdSet(normalize(t, items)) || strings.Contains(f.Data, app.Work) {
				t.Fatalf("pushed approvals leak a path: %s", f.Data)
			}
			app.Contract(t, approvalsScenario, "sse:kira:approvals:changed#afterApprove", normalize(t, items), apItemMask)
			break
		}
	}
	if slices.ContainsFunc(frame, func(it approvals.Item) bool { return it.Kind == approvals.KindDbQuery }) {
		t.Fatalf("pushed approvals hold a studio item: %v", apIDs(frame))
	}

	// Agent input off: refused, item stays, agent stays blocked.
	setAgent(false)
	r, _ = apAnswer(t, p, []string{denied.ID}, false)
	if r.Status != http.StatusForbidden || r.code(t) != "E_AGENT_INPUT_OFF/device" {
		t.Fatalf("answer without agent input = %d %s", r.Status, r.Body)
	}
	if !apListed(t, app, denied.ID) {
		t.Fatalf("refused answer removed %s", denied.ID)
	}
	if !apPending(call2) {
		t.Fatal("refused answer unblocked the agent")
	}
	setAgent(true)

	// Deny blocks the step.
	r, res = apAnswer(t, p, []string{denied.ID}, false)
	if r.Status != http.StatusOK || len(res) != 1 || res[0].Error != "" {
		t.Fatalf("deny = %d %s", r.Status, r.Body)
	}
	app.Contract(t, approvalsScenario, "http:POST /api/approvals/answer#denied", r.raw(t))
	if got := apWant(t, call2); got.Outcome != "denied" || got.TaskID != "" {
		t.Fatalf("result 2 = %+v, want denied", got)
	}
	if b, err = app.W.AdeTask.Board(ctx); err != nil {
		t.Fatal(err)
	}
	children = 0
	for _, tk := range b.Tasks {
		if tk.ParentID == orch.ID {
			children++
		}
	}
	if children != 1 {
		t.Fatalf("children after a denial = %d, want 1", children)
	}

	r, res = apAnswer(t, p, []string{dbID}, true)
	if r.Status != http.StatusOK || len(res) != 1 || res[0].Code != "E_NOT_FOUND" || res[0].Error == "" {
		t.Fatalf("answer of a studio item = %d %s", r.Status, r.Body)
	}
	if !apListed(t, app, dbID) {
		t.Fatalf("phone answer removed %s", dbID)
	}
	app.Contract(t, approvalsScenario, "http:POST /api/approvals/answer#notPhoneKind", r.raw(t), flowtest.Replace(dbID, "db.query:p637"))

	// An expired device token is refused; the first refusal clears its cookie.
	call3 := apSpawn(t, app, orch.ID, "Expired one")
	expired := apTaskItem(t, app, "Expired one")
	q := newPhone(t, st.AppURL)
	q.pair(app, "Bo's phone")
	app.Clock(testseam.ClockPhone).Advance(deviceLife + time.Hour)
	if r := q.get("/api/approvals"); r.Status != http.StatusUnauthorized || r.code(t) != "E_EXPIRED" {
		t.Fatalf("expired GET /api/approvals = %d %s", r.Status, r.Body)
	}
	r, _ = apAnswer(t, p, []string{expired.ID}, true)
	if r.Status != http.StatusUnauthorized || r.code(t) != "E_EXPIRED" {
		t.Fatalf("expired answer = %d %s", r.Status, r.Body)
	}
	app.Contract(t, approvalsScenario, "http:POST /api/approvals/answer#expired", r.raw(t))
	if !apListed(t, app, expired.ID) {
		t.Fatalf("expired answer removed %s", expired.ID)
	}
	if !apPending(call3) {
		t.Fatal("expired answer unblocked the agent")
	}
}

// Another agent's note edit lands at once: no approval card reaches the phone.
func TestPhoneNoFileApproval(t *testing.T) {
	app := wireapp.New(t)
	task, err := app.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{Title: "Login form"})
	if err != nil {
		t.Fatal(err)
	}
	where, err := app.W.AdeTask.DetailsFolder(ctx, adewire.TaskArgs{TaskID: task.ID})
	if err != nil {
		t.Fatal(err)
	}
	const rel = "notes/20261101T100000-s2.md"
	sync := func(session string) string {
		res, err := app.Test.SyncTaskFiles(ctx, testseam.SyncTaskFilesArgs{TaskID: task.ID, SessionID: session, Paths: []string{rel}})
		if err != nil {
			t.Fatal(err)
		}
		return res.Reply
	}
	path := filepath.Join(where.Path, rel)
	if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(path, []byte("Check the error states."), 0o644); err != nil {
		t.Fatal(err)
	}
	if reply := sync("session-2"); !strings.HasPrefix(reply, "accepted 1") {
		t.Fatalf("session-2 note = %q", reply)
	}
	if _, err := app.W.AdeTask.AddNote(ctx, adewire.AddNoteArgs{TaskID: task.ID, Body: "Newer note."}); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(path, []byte("Check the error states and the empty form."), 0o644); err != nil {
		t.Fatal(err)
	}
	if reply := sync("session-1"); !strings.HasPrefix(reply, "accepted 1, invalid 0") {
		t.Fatalf("session-1 edit = %q, want accepted at once", reply)
	}
	st := serve(t, app)
	p := newPhone(t, st.AppURL)
	deviceID := p.pair(app, "Ana's phone")
	if err := app.W.Mobile.SetDevicePermissions(bridge.MobileDevicePermissionsArgs{ID: deviceID, AgentInput: true}); err != nil {
		t.Fatal(err)
	}
	if _, err := app.W.Mobile.SetAgentInputEnabled(bridge.MobileSetAgentInputArgs{Enabled: true}); err != nil {
		t.Fatal(err)
	}
	r := p.get("/api/approvals")
	var listed []approvals.Item
	r.json(t, &listed)
	if len(listed) != 0 {
		t.Fatalf("phone approvals = %v, want none", apIDs(listed))
	}
	app.Contract(t, approvalsScenario, "http:GET /api/approvals#afterNoteEdit", r.raw(t), apItemMask)
}

type prepareReply struct {
	Items []agentmcp.Item `json:"items"`
}

// A worktree.prepare request lists on the phone without paths and answers like a task request.
func TestPhoneWorktreePrepareApproval(t *testing.T) {
	app := wireapp.New(t)
	bare := app.NewBare("api-remote")
	seed := app.NewRepo("api-seed")
	seed.Commit("base", map[string]string{"base.txt": "base\n"})
	bare.PushFrom(seed)
	repo := bare.Clone(filepath.Join(app.Work, "api"))
	repo.Git("checkout", "-q", "-b", "sara/topic", "main")
	repo.Commit("topic", map[string]string{"b.txt": "topic\n"})
	repo.Git("push", "-q", "origin", "sara/topic")
	repo.Git("checkout", "-q", "main")
	repo.Git("config", "user.email", "me@example.com")
	rec, err := app.W.CodeWorkspace.ImportRepo(ctx, bridge.CodeWorkspaceImportArgs{Path: repo.Dir})
	if err != nil {
		t.Fatal(err)
	}
	script := "echo prepared > prepared.marker"
	text := fmt.Sprintf("path: %q\nworktree:\n  prepare_script: %q\n", rec.RepoID, script)
	if _, err := app.W.RepoConfigSvc.SaveFile(repocfg.SaveArgs{Path: rec.RepoID, Text: text}); err != nil {
		t.Fatalf("save the repo file: %v", err)
	}
	res, err := app.W.AdeTask.AddExistingBranch(ctx, adewire.AddExistingBranchArgs{CodeRepoID: rec.ID, Name: "sara/topic"})
	if err != nil {
		t.Fatal(err)
	}

	st := serve(t, app)
	p := newPhone(t, st.AppURL)
	deviceID := p.pair(app, "Ana's phone")
	if err := app.W.Mobile.SetDevicePermissions(bridge.MobileDevicePermissionsArgs{ID: deviceID, AgentInput: true}); err != nil {
		t.Fatal(err)
	}
	if _, err := app.W.Mobile.SetAgentInputEnabled(bridge.MobileSetAgentInputArgs{Enabled: true}); err != nil {
		t.Fatal(err)
	}
	type outcome struct {
		res prepareReply
		err error
	}
	out := make(chan outcome, 1)
	tools := orchestratorTools(t, app, res.Task.ID)
	callCtx, cancel := context.WithCancel(ctx)
	t.Cleanup(cancel)
	go func() {
		var r prepareReply
		err := callTool(callCtx, tools, "state", map[string]any{"action": "worktree.prepare", "args": map[string]any{}}, &r)
		out <- outcome{r, err}
	}()
	var item approvals.Item
	testx.WaitUntil(t, waitFor, func() bool {
		all, err := app.W.ApprovalsSvc.List()
		if err != nil {
			t.Fatal(err)
		}
		for _, it := range all {
			if it.Kind == approvals.KindWorktreePrepare {
				item = it
				return true
			}
		}
		return false
	})

	r := p.get("/api/approvals")
	if r.Status != http.StatusOK {
		t.Fatalf("GET /api/approvals = %d %s", r.Status, r.Body)
	}
	var listed []approvals.Item
	r.json(t, &listed)
	if got, want := apIDs(listed), []string{item.ID}; !slices.Equal(got, want) {
		t.Fatalf("phone approvals = %v, want %v", got, want)
	}
	if cwdSet(r.raw(t)) || strings.Contains(string(r.Body), app.Work) {
		t.Fatalf("phone approvals leak a path: %s", r.Body)
	}
	app.Contract(t, approvalsScenario, "http:GET /api/approvals#worktreePrepare", r.raw(t), apItemMask)

	r, answered := apAnswer(t, p, []string{item.ID}, true)
	if r.Status != http.StatusOK || len(answered) != 1 || answered[0].Error != "" {
		t.Fatalf("approve = %d %s", r.Status, r.Body)
	}
	select {
	case o := <-out:
		if o.err != nil || len(o.res.Items) != 1 || o.res.Items[0].Status == agentmcp.StatusDenied || o.res.Items[0].Status == agentmcp.StatusFailed {
			t.Fatalf("worktree.prepare = %+v, %v; want the script started", o.res, o.err)
		}
	case <-time.After(waitFor):
		t.Fatal("worktree.prepare did not answer")
	}
}
