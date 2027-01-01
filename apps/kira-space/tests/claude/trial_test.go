package claude

// TestAgentTrial works one task through Kira with a real orchestrator, as in use, and records every
// call it and its spawned agent make. A probe, not a quality gate: assertions cover Kira only and
// every one is conditional on the call log, so a model that skips a step never fails the test.
//
// Opt-in twice over: the nested module, and KIRA_TRIAL=run (bun run test:claude:trial). Knobs:
// KIRA_TRIAL_OUT (report dir, never under docs/), KIRA_TRIAL_MODEL (comparison runs),
// KIRA_TRIAL_TOKENS (token cap over every session, 0 for none), KIRA_TRIAL_DUMP (transcript copies,
// never committed).

import (
	"encoding/json"
	"os"
	"os/exec"
	"path/filepath"
	"slices"
	"strconv"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/approvals"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/dbmcp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/oplog"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/terminal"
)

const (
	trialWall  = 15 * time.Minute
	trialQuiet = 30 * time.Second
	trialPoll  = 5 * time.Second
	// trialGrace is how long a mailbox event may stay undelivered once every session is quiet; the
	// report names it.
	trialGrace = 150 * time.Second
	// trialDefaultTokens caps every session: twice the measured 1,058,377 of one run; 0 is no cap.
	trialDefaultTokens = 2_120_000
)

// trialChecklist is the Kira actions the prompt names, in the order real use expects; the report
// lists the ones no call used.
var trialChecklist = []string{
	"workflow.pick", "steps.set", "step.enter", "note.add", "step.finish", trialWorktreeAdd,
	"agent.spawn", "status.set", "message.send", "step.decide", "exec",
}

// trialWorktreeAdd is the Bash command that makes the trial's worktree; the report counts it as one
// checklist action.
const trialWorktreeAdd = "git worktree add"

// trialExecTool is the session server's exec tool as the transcript names it.
const trialExecTool = "mcp__" + dbmcp.SessionServerName + "__exec"

const trialPlaybook = `# Trial playbook

Use for the agent trial: add one small file on its own branch and push it.

## Plan

Decide the file path and the branch.

Done when: the plan is noted.

## Build

Write the file on the branch and commit it.

Done when: the file exists with the text.

Done when: the commit is on the branch.

## Ship

Push the branch.

Done when: the remote has the branch.
`

func trialPrompt(model string) string {
	return "Your task: add docs/trial.txt containing the text `trial ok` on a second branch feat/trial-docs and push it.\n\n" +
		"Work it through Kira as you normally would. Kira actions to use, in the order real use expects:\n" +
		"1. workflow.pick: pick a playbook, with a reason.\n" +
		"2. steps.set from the playbook's phases, with the Build phase's substeps from its Done when lines.\n" +
		"3. step.enter the first phase, note.add with the plan, step.finish done.\n" +
		"4. In Bash, git worktree add feat/trial-docs under the task worktree folder (state.yaml worktrees); add a link to the task in the task folder's links.yaml.\n" +
		"5. step.enter Build; agent.spawn an agent named Build on that worktree, model " + model + ", effort low. " +
		"Its prompt tells it to write the file, commit it with Bash git, tick its own substeps with steps.set, " +
		"edit its own handover draft, send you a message.send saying it is done, end its turn once before it finishes (the stop gate answers), then finish its step.\n" +
		"6. status.set with the status of the task while the agent works; then end your turn.\n" +
		"7. When the agent's message arrives: reply to it with message.send (one line), then step.decide Build as divergence with a reason.\n" +
		"8. step.enter Ship; push feat/trial-docs through exec with git; step.finish.\n"
}

func trialEnvInt(t *testing.T, name string, def int) int {
	t.Helper()
	raw := os.Getenv(name)
	if raw == "" {
		return def
	}
	n, err := strconv.Atoi(raw)
	if err != nil || n < 0 {
		t.Fatalf("%s = %q, want a non-negative integer", name, raw)
	}
	return n
}

func trialOutDir(t *testing.T) string {
	t.Helper()
	dir := os.Getenv("KIRA_TRIAL_OUT")
	if dir == "" {
		dir = filepath.Join(os.TempDir(), "kira-agent-trial", time.Now().UTC().Format("20060102T150405Z"))
	}
	abs, err := filepath.Abs(dir)
	if err != nil {
		t.Fatal(err)
	}
	if slices.Contains(strings.Split(abs, string(filepath.Separator)), "docs") {
		t.Fatalf("KIRA_TRIAL_OUT %s is under docs/; reports are never committed", abs)
	}
	return abs
}

// trialSess is one trial session: the orchestrator, then each spawned agent in the order the window
// opened it, named after the spawn events. Taken while the terminals are open: a stopped session
// loses its terminal id.
type trialSess struct{ Name, TerminalID, AgentSessionID string }

func (f *adeFixture) trialSessions(t *testing.T, orch adewire.Launch, o *opened, spawnNames []string) []trialSess {
	t.Helper()
	out := []trialSess{{Name: "orchestrator", TerminalID: orch.TerminalID, AgentSessionID: f.session(t, orch.SessionID).AgentSessionID}}
	res, err := f.W.AdeTask.Sessions(ctx)
	if err != nil {
		t.Fatal(err)
	}
	for i, term := range o.all() {
		name := "agent" + strconv.Itoa(i+1)
		if i < len(spawnNames) {
			name = spawnNames[i]
		}
		for _, s := range res.Sessions {
			if s.TerminalID == term {
				out = append(out, trialSess{Name: name, TerminalID: term, AgentSessionID: s.AgentSessionID})
			}
		}
	}
	return out
}

func (f *adeFixture) trialLogs(t *testing.T, sess []trialSess) []trialLog {
	t.Helper()
	var logs []trialLog
	for _, s := range sess {
		logs = append(logs, trialLog{Name: s.Name, Msgs: f.transcript(t, s.AgentSessionID)})
	}
	return logs
}

func (f *adeFixture) spawnNames(t *testing.T, taskID string) []string {
	t.Helper()
	var names []string
	for _, e := range f.timelineOf(t, taskID).Events {
		if e.Kind == adewire.EventSpawn && e.Spawn != nil {
			names = append(names, e.Spawn.Name)
		}
	}
	return names
}

func totalTokens(logs []trialLog) int {
	n := 0
	for _, lg := range logs {
		n += transcriptTokens(lg.Msgs)
	}
	return n
}

// stateArg is a string field of a state call's args.
func stateArg(c trialCall, key string) string {
	var a struct {
		Args map[string]any `json:"args"`
	}
	_ = json.Unmarshal(c.Args, &a)
	s, _ := a.Args[key].(string)
	return s
}

func bashCommand(c trialCall) string {
	var a struct {
		Command string `json:"command"`
	}
	_ = json.Unmarshal(c.Args, &a)
	return a.Command
}

func gitOut(dir string, args ...string) (string, error) {
	out, err := exec.Command("git", append([]string{"-C", dir}, args...)...).Output()
	return strings.TrimSpace(string(out)), err
}

// trialLastCost is the cost the CLI keeps per project in its config under the temp HOME, when it
// writes one (it does not on every CLI version).
func trialLastCost(home string) float64 {
	raw, err := os.ReadFile(filepath.Join(home, ".claude.json"))
	if err != nil {
		return 0
	}
	var doc struct {
		Projects map[string]struct {
			LastCost float64 `json:"lastCost"`
		} `json:"projects"`
	}
	if json.Unmarshal(raw, &doc) != nil {
		return 0
	}
	var total float64
	for _, p := range doc.Projects {
		total += p.LastCost
	}
	return total
}

func TestAgentTrial(t *testing.T) {
	skipUnlessOptIn(t, "KIRA_TRIAL", "agent trial")
	model := os.Getenv("KIRA_TRIAL_MODEL")
	if model == "" {
		model = claudeModel
	}
	tokenCap := trialEnvInt(t, "KIRA_TRIAL_TOKENS", trialDefaultTokens)
	outDir := trialOutDir(t)
	t.Logf("trial report: %s", outDir)

	f := newAdeFixtureWith(t, allowTrial)
	f.setModel(model)
	if _, err := f.W.AdeTask.SavePlaybook(ctx, adewire.SavePlaybookArgs{FileName: "trial.md", Text: trialPlaybook}); err != nil {
		t.Fatalf("SavePlaybook: %v", err)
	}
	task := f.createTask(t, "Agent trial")
	orch, mark := f.openOrchestrator(t, task, "feat/trial")
	o := f.installOpener(t, orch.Cwd)
	folder, err := f.W.AdeTask.DetailsFolder(ctx, adewire.TaskArgs{TaskID: task.ID})
	if err != nil {
		t.Fatal(err)
	}

	dialogs := []func() int{f.approvePrompts(t, mark, orch.TerminalID)}
	stopApprovals := answerApprovals(f.realApp, true, approvals.KindExecRun)
	approved := -1
	t.Cleanup(func() {
		if approved < 0 {
			stopApprovals()
		}
	})

	start := time.Now()
	if err := f.W.AdeTask.Send(ctx, adewire.SendArgs{SessionID: orch.SessionID, Message: trialPrompt(model)}); err != nil {
		t.Fatalf("Send: %v", err)
	}

	stop := ""
	watched, lastEvents, lastChange := 0, -1, time.Now()
	for stop == "" {
		time.Sleep(trialPoll)
		for ; watched < len(o.all()); watched++ {
			dialogs = append(dialogs, f.approvePrompts(t, 0, o.all()[watched]))
		}
		// A Notification is the CLI's idle nudge or a dialog the test presses: not progress.
		n := 0
		for _, e := range f.agentEvents(t, 0, "") {
			if e.Event != "Notification" {
				n++
			}
		}
		if n != lastEvents {
			lastEvents, lastChange = n, time.Now()
		}
		switch {
		case time.Since(start) > trialWall:
			stop = "wall stop"
		case tokenCap > 0 && totalTokens(f.trialLogs(t, f.trialSessions(t, orch, o, f.spawnNames(t, task.ID)))) > tokenCap:
			stop = "budget stop"
		case time.Since(lastChange) >= trialQuiet && f.trialQuiescent(t, task.ID, orch.TerminalID, time.Since(lastChange) >= trialGrace):
			stop = "quiescent"
		}
	}
	wall := time.Since(start)

	// Kira's side first: closing a terminal can still move the timeline.
	events := f.timelineOf(t, task.ID)
	handovers, err := f.W.AdeTask.Handovers(ctx, adewire.TaskArgs{TaskID: task.ID})
	if err != nil {
		t.Fatalf("Handovers: %v", err)
	}
	artifacts, err := f.W.AdeTask.Artifacts(ctx, adewire.TaskArgs{TaskID: task.ID})
	if err != nil {
		t.Fatalf("Artifacts: %v", err)
	}
	board, boardErr := f.W.AdeTask.Board(ctx)
	opRows, err := f.W.Ops.Recent(bridge.OpsRecentArgs{Limit: 500})
	if err != nil {
		t.Fatalf("Ops.Recent: %v", err)
	}
	var ops []oplog.Record
	for _, r := range opRows {
		if r.TaskID == task.ID {
			ops = append(ops, r)
		}
	}
	stateYAML, _ := os.ReadFile(filepath.Join(folder.Path, "state.yaml"))
	sess := f.trialSessions(t, orch, o, f.spawnNames(t, task.ID))

	approved = stopApprovals()
	pressed := 0
	for _, d := range dialogs {
		pressed += d()
	}
	for _, id := range append([]string{orch.TerminalID}, o.all()...) {
		_ = f.W.Terminal.Close(terminal.CloseArgs{TerminalID: id})
	}
	time.Sleep(3 * time.Second)

	logs := f.trialLogs(t, sess)
	f.dialogMu.Lock()
	dialogTexts := slices.Clone(f.dialogs)
	f.dialogMu.Unlock()
	in := trialInput{
		DialogTexts: dialogTexts,
		Model:       model, Wall: wall, Stop: stop, Logs: logs, Ops: ops, Events: events.Events, TaskDir: folder.Path,
		StepsText: events.StepsText, Dialogs: pressed, Approvals: approved, Checklist: trialChecklist,
	}
	if cost := trialLastCost(f.Home); cost > 0 {
		in.Notes = append(in.Notes, "CLI lastCost under the temp HOME: "+strconv.FormatFloat(cost, 'f', 4, 64)+" USD")
	}
	in.Notes = append(in.Notes, f.trialDiagnostics(t, sess, events, ops)...)
	sum := analyzeTrial(in)
	in.Notes = append(in.Notes, "token cap "+strconv.Itoa(tokenCap)+" (0 is none)")
	if err := writeTrialReport(outDir, in, sum); err != nil {
		t.Fatalf("write report: %v", err)
	}
	if dump := os.Getenv("KIRA_TRIAL_DUMP"); dump != "" {
		f.dumpTranscripts(t, dump, sess)
	}
	t.Logf("trial: stop %s, wall %s, tokens %d %v, %d calls, report %s", stop, wall.Round(time.Second), sum.TotalTokens, sum.Tokens, len(sum.Calls), outDir)

	// Assertions: Kira only.
	for _, line := range sum.NoEvent {
		t.Errorf("accepted state calls without their timeline event: %s", line)
	}
	for _, line := range sum.KiraFaults {
		t.Errorf("Kira fault: %s", line)
	}
	if boardErr != nil || len(board.Tasks) == 0 {
		t.Errorf("Board after the run: %d tasks, err %v", len(board.Tasks), boardErr)
	}
	f.assertTrialState(t, sum, events, handovers.Handovers, artifacts.Artifacts, board.Branches, string(stateYAML), stop, folder.Path, task.ID)
}

// trialQuiescent: the orchestrator's last hook event is a Stop and no mailbox event waits, or the
// grace for one is over.
func (f *adeFixture) trialQuiescent(t *testing.T, taskID, orchTerminal string, graceOver bool) bool {
	t.Helper()
	var evs []agentEvent
	for _, e := range f.agentEvents(t, 0, orchTerminal) {
		// SubagentStop trails the Stop once a spawned session ends.
		if e.Event != "Notification" && e.Event != "SubagentStop" {
			evs = append(evs, e)
		}
	}
	if len(evs) == 0 || evs[len(evs)-1].Event != "Stop" || !slices.ContainsFunc(evs, func(e agentEvent) bool { return e.Event == "UserPromptSubmit" }) {
		return false
	}
	for _, e := range f.timelineOf(t, taskID).Events {
		if e.Kind == adewire.EventMessage && e.DeliveredAt == 0 && !graceOver {
			return false
		}
	}
	return true
}

// trialDiagnostics names what the report cannot see from the transcripts: each session's record and
// transcript, the last hook events per terminal, undelivered mailbox events and op rows by kind.
func (f *adeFixture) trialDiagnostics(t *testing.T, sess []trialSess, tl adewire.TaskTimeline, ops []oplog.Record) []string {
	t.Helper()
	var notes []string
	for _, s := range sess {
		var last []string
		for _, e := range f.agentEvents(t, 0, s.TerminalID) {
			last = append(last, e.Event)
		}
		notes = append(notes, "session "+s.Name+" agent session "+s.AgentSessionID+" transcript "+f.transcriptPath(s.AgentSessionID)+
			"; hook events: "+strings.Join(last[max(0, len(last)-12):], " "))
	}
	for _, e := range tl.Events {
		if e.Kind == adewire.EventMessage && e.DeliveredAt == 0 {
			notes = append(notes, "undelivered message event "+e.ID+" from "+e.Actor.Role+" "+e.Actor.Name+": "+tail(e.Text, 120))
		}
	}
	kinds := map[string]int{}
	for _, r := range ops {
		kinds[r.Category+"/"+r.Kind]++
	}
	keys := make([]string, 0, len(kinds))
	for k := range kinds {
		keys = append(keys, k)
	}
	slices.Sort(keys)
	for _, k := range keys {
		notes = append(notes, "op rows "+k+": "+strconv.Itoa(kinds[k]))
	}
	return notes
}

func (f *adeFixture) dumpTranscripts(t *testing.T, dir string, sess []trialSess) {
	t.Helper()
	if err := os.MkdirAll(dir, 0o755); err != nil {
		t.Fatal(err)
	}
	for _, s := range sess {
		if path := f.transcriptPath(s.AgentSessionID); path != "" {
			if raw, err := os.ReadFile(path); err == nil {
				_ = os.WriteFile(filepath.Join(dir, s.Name+"-"+s.AgentSessionID+".jsonl"), raw, 0o644)
			}
		}
	}
	t.Logf("%d session transcripts dumped to %s", len(sess), dir)
}

// assertTrialState checks the call log against what Kira holds; each check runs only when the log
// shows the model did the step.
func (f *adeFixture) assertTrialState(t *testing.T, sum trialSummary, tl adewire.TaskTimeline, handovers []adewire.Handover,
	artifacts []adewire.Artifact, branches []adewire.Branch, stateYAML, stop, taskDir, taskID string) {
	t.Helper()
	accepted := func(action string) []trialCall {
		var out []trialCall
		for _, c := range sum.Calls {
			if c.isKira() && c.Action == action && !c.Refused {
				out = append(out, c)
			}
		}
		return out
	}
	for _, c := range accepted("status.set") {
		want := strings.TrimSpace(stateArg(c, "text"))
		if !slices.ContainsFunc(tl.Events, func(e adewire.TimelineEvent) bool {
			return e.Kind == adewire.EventStatusSet && e.Text == want
		}) {
			t.Errorf("status.set text %q has no status.set event carrying it", want)
		}
	}
	for _, c := range accepted("note.add") {
		want := strings.TrimSpace(stateArg(c, "text"))
		if !slices.ContainsFunc(handovers, func(h adewire.Handover) bool { return strings.Contains(h.Body, want) }) {
			t.Errorf("note.add %q is not in the task's handovers", tail(want, 80))
		}
	}
	if len(sum.Calls) > 0 && strings.TrimSpace(tl.StepsText) != "" {
		stateHas := func() (missing string) {
			raw, _ := os.ReadFile(filepath.Join(taskDir, "state.yaml"))
			stateYAML = string(raw)
			for _, line := range strings.Split(tl.StepsText, "\n") {
				if strings.TrimSpace(line) != "" && !strings.Contains(stateYAML, strings.TrimSpace(line)) {
					return line
				}
			}
			return ""
		}
		missing := stateHas()
		for deadline := time.Now().Add(15 * time.Second); missing != "" && time.Now().Before(deadline); missing = stateHas() {
			time.Sleep(time.Second)
		}
		if missing != "" {
			t.Errorf("state.yaml lacks the StepsText line %q", missing)
		}
	}
	if slices.ContainsFunc(sum.Calls, func(c trialCall) bool { return c.kind() == trialWorktreeAdd && !c.IsError }) {
		i := slices.IndexFunc(branches, func(b adewire.Branch) bool { return b.TaskID == taskID && b.Name == "feat/trial-docs" })
		switch {
		case i < 0:
			t.Errorf("git worktree add ran and feat/trial-docs has no branch row")
		case branches[i].Worktree == "":
			t.Errorf("branch feat/trial-docs has no worktree path")
		default:
			if st, err := os.Stat(branches[i].Worktree); err != nil || !st.IsDir() {
				t.Errorf("branch feat/trial-docs worktree %s is missing: %v", branches[i].Worktree, err)
			}
		}
	}
	// A Bash git commit that succeeded: the worktree it ran in holds a commit over main.
	for _, c := range sum.Calls {
		if c.Tool != "Bash" || c.IsError || !strings.Contains(bashCommand(c), "git commit") || c.Session == "orchestrator" {
			continue
		}
		for _, b := range branches {
			if b.TaskID != taskID || b.Name != "feat/trial-docs" || b.Worktree == "" {
				continue
			}
			if n, err := gitOut(b.Worktree, "rev-list", "--count", "main..HEAD"); err != nil || n == "0" {
				t.Errorf("%s ran git commit (%s) and %s holds no commit over main: %q %v", c.Session, c.ID, b.Name, n, err)
			}
		}
	}
	for _, c := range sum.Calls {
		if c.Tool != trialExecTool || c.Refused {
			continue
		}
		var a struct {
			Command string `json:"command"`
		}
		_ = json.Unmarshal(c.Args, &a)
		fields := strings.Fields(a.Command)
		if len(fields) < 3 || fields[0] != "git" || fields[1] != "push" || pushFailed(c.Result) {
			continue
		}
		ref := fields[len(fields)-1]
		if _, after, ok := strings.Cut(ref, ":"); ok {
			ref = after
		}
		if strings.HasPrefix(ref, "-") || ref == "origin" {
			continue
		}
		remote, rerr := gitOut(f.bare.Dir, "rev-parse", "refs/heads/"+ref)
		local, lerr := gitOut(f.repo.Dir, "rev-parse", ref)
		if rerr != nil || lerr != nil || remote != local {
			t.Errorf("accepted push of %q: remote %q (%v), local clone %q (%v)", ref, remote, rerr, local, lerr)
		}
	}
	if links := filepath.Join(taskDir, "links.yaml"); slices.ContainsFunc(sum.HandEdits, func(c trialCall) bool {
		return !c.IsError && strings.HasSuffix(trialEditedFile(c, taskDir), "links.yaml")
	}) && !strings.Contains(stateYAML, "fileErrors") {
		raw, _ := os.ReadFile(links)
		shows := slices.ContainsFunc(artifacts, func(a adewire.Artifact) bool {
			return (a.Ref != "" && strings.Contains(string(raw), a.Ref)) || (a.URL != "" && strings.Contains(string(raw), a.URL))
		})
		if !shows {
			t.Errorf("links.yaml was written but no artifact shows its link; artifacts %+v", artifacts)
		}
	}
	for _, c := range accepted("message.send") {
		want := strings.TrimSpace(stateArg(c, "text"))
		i := slices.IndexFunc(tl.Events, func(e adewire.TimelineEvent) bool {
			return e.Kind == adewire.EventMessage && strings.Contains(e.Text, want)
		})
		switch {
		case i < 0:
			t.Errorf("message.send %q has no message event", tail(want, 80))
		case stop == "quiescent" && tl.Events[i].DeliveredAt == 0:
			t.Errorf("message %q was never delivered", tail(want, 80))
		}
	}
}

func pushFailed(result string) bool {
	low := strings.ToLower(result)
	for _, w := range []string{"fatal", "rejected", "denied", "declined", "refused"} {
		if strings.Contains(low, w) {
			return true
		}
	}
	return false
}
