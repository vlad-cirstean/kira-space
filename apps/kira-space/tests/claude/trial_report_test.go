package claude

import (
	"cmp"
	"encoding/json"
	"fmt"
	"maps"
	"os"
	"path/filepath"
	"regexp"
	"slices"
	"sort"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/oplog"
)

const (
	trialKiraPrefix = "mcp__kira-space__"
	trialGateMarker = "Stop hook feedback"
)

// trialEventKind is the timeline event kind an accepted state action writes, "" for none.
// step.decide maps by its decision.
func trialEventKind(action string, args json.RawMessage) string {
	switch action {
	case "steps.set", "step.enter", "step.goto", "step.finish", "workflow.pick", "status.set":
		return action
	case "message.send":
		return adewire.EventMessage
	case "agent.spawn":
		return adewire.EventSpawn
	case "step.decide":
		var a struct {
			Args struct {
				Decision string `json:"decision"`
			} `json:"args"`
		}
		_ = json.Unmarshal(args, &a)
		switch a.Args.Decision {
		case adewire.DecisionDivergence:
			return adewire.EventDivergence
		case adewire.DecisionSendBack:
			return adewire.EventStepGoto
		case adewire.DecisionAccept, adewire.DecisionSkip:
			return adewire.EventStepFinish
		}
	}
	return ""
}

// trialLog is one session's parsed transcript; Name is "orchestrator" or the spawned agent's name.
type trialLog struct {
	Name string
	Msgs []streamMsg
}

// trialOp is the op-log row Kira recorded for a call.
type trialOp struct {
	Kind       string  `json:"kind"`
	Status     string  `json:"status"`
	DurationMs *int    `json:"durationMs"`
	Command    *string `json:"command,omitempty"`
	Error      *string `json:"error,omitempty"`
}

// trialCall is one tool call of a session, joined to Kira's op row when it has one.
type trialCall struct {
	Session    string          `json:"session"`
	ID         string          `json:"id"`
	Tool       string          `json:"tool"`
	Action     string          `json:"action,omitempty"`
	Args       json.RawMessage `json:"args"`
	Result     string          `json:"result"`
	IsError    bool            `json:"isError"`
	Refused    bool            `json:"refused"`
	Start      string          `json:"start"`
	End        string          `json:"end,omitempty"`
	DurationMs int             `json:"durationMs"`
	Tokens     int             `json:"tokens"`
	Op         *trialOp        `json:"op,omitempty"`
	start      time.Time
}

// kind is the op kind Kira gives the call: the state action, a Bash git worktree add, else the
// tool's short name.
func (c trialCall) kind() string {
	if c.Action != "" {
		return c.Action
	}
	if c.Tool == "Bash" && strings.Contains(bashCommand(c), trialWorktreeAdd) {
		return trialWorktreeAdd
	}
	return trialShort(c.Tool)
}

func (c trialCall) isKira() bool { return strings.HasPrefix(c.Tool, trialKiraPrefix) }

func trialShort(tool string) string {
	if rest, ok := strings.CutPrefix(tool, "mcp__"); ok {
		if _, name, ok := strings.Cut(rest, "__"); ok {
			return name
		}
	}
	return tool
}

// trialRefused reports whether a tool result is a refusal: an error result, or a state reply (JSON
// with a summary, or text whose first line is the summary) that counts an item not done, pending
// or waiting.
func trialRefused(isKiraState bool, text string, isError bool) bool {
	if isError {
		return true
	}
	if !isKiraState {
		return false
	}
	summary, _, _ := strings.Cut(text, "\n")
	if strings.HasPrefix(text, "{") {
		var reply struct {
			Summary string `json:"summary"`
		}
		if json.Unmarshal([]byte(text), &reply) == nil {
			summary = reply.Summary
		}
	}
	for _, part := range strings.Split(summary, ", ") {
		fields := strings.Fields(part)
		if len(fields) == 2 && !slices.Contains([]string{"done", "pending", "waiting"}, fields[1]) {
			return true
		}
	}
	return false
}

func parseTrialTime(s string) time.Time {
	ts, _ := time.Parse(time.RFC3339Nano, s)
	return ts
}

// finalUsage is the usage of each assistant message id: a message split over several lines repeats
// the block, the last line holds the final counts.
func finalUsage(msgs []streamMsg) map[string]tokenUsage {
	out := map[string]tokenUsage{}
	for _, m := range msgs {
		if m.Type == "assistant" && m.Message.ID != "" {
			out[m.Message.ID] = m.Message.Usage
		}
	}
	return out
}

// transcriptTokens is the tokens a session spent: input, cache write, cache read and output of
// every assistant message.
func transcriptTokens(msgs []streamMsg) int {
	total := 0
	for _, u := range finalUsage(msgs) {
		total += u.total()
	}
	return total
}

// transcriptCost is the session's USD total from its last cost-state transcript line.
func transcriptCost(msgs []streamMsg) float64 {
	var cost float64
	for _, m := range msgs {
		if m.Type == "cost-state" {
			cost = m.StateCostUSD
		}
	}
	return cost
}

// userText is the text of a user line: a plain string or the text blocks.
func userText(m streamMsg) string {
	var s string
	if json.Unmarshal(m.Message.Content, &s) == nil {
		return s
	}
	var sb strings.Builder
	for _, b := range blocks(m) {
		if b.Type == "text" {
			sb.WriteString(b.Text)
		}
	}
	return sb.String()
}

// gateLines are the Stop-hook answers a session received.
func gateLines(msgs []streamMsg) []string {
	var out []string
	for _, m := range msgs {
		if m.Type != "user" {
			continue
		}
		if txt := userText(m); strings.Contains(txt, trialGateMarker) {
			out = append(out, txt)
		}
	}
	return out
}

// trialCalls lists every tool call of the logs, ordered by start time.
func trialCalls(logs []trialLog) []trialCall {
	var out []trialCall
	for _, lg := range logs {
		usage := finalUsage(lg.Msgs)
		at := map[string]int{}
		for _, m := range lg.Msgs {
			switch m.Type {
			case "assistant":
				for _, b := range blocks(m) {
					if b.Type != "tool_use" {
						continue
					}
					c := trialCall{Session: lg.Name, ID: b.ID, Tool: b.Name, Args: b.Input, Start: m.Timestamp,
						start: parseTrialTime(m.Timestamp), Tokens: usage[m.Message.ID].total()}
					if strings.HasSuffix(b.Name, "__state") {
						var a struct {
							Action string `json:"action"`
						}
						_ = json.Unmarshal(b.Input, &a)
						c.Action = a.Action
					}
					at[b.ID] = len(out)
					out = append(out, c)
				}
			case "user":
				for _, b := range blocks(m) {
					i, ok := at[b.ToolUseID]
					if b.Type != "tool_result" || !ok {
						continue
					}
					c := &out[i]
					c.Result, c.IsError, c.End = toolResultText(b), b.IsError, m.Timestamp
					if end := parseTrialTime(m.Timestamp); !end.IsZero() && !c.start.IsZero() {
						c.DurationMs = int(end.Sub(c.start).Milliseconds())
					}
					c.Refused = trialRefused(c.isKira() && c.Action != "", c.Result, c.IsError)
				}
			}
		}
	}
	sort.SliceStable(out, func(i, j int) bool { return out[i].start.Before(out[j].start) })
	return out
}

// joinOps pairs each Kira MCP call with an op row of its kind, in start order, and returns the
// mcp rows no call took.
func joinOps(calls []trialCall, ops []oplog.Record) (unmatched []oplog.Record) {
	rows := map[string][]oplog.Record{}
	for _, r := range ops {
		if r.Category == oplog.CategoryMCP {
			rows[r.Kind] = append(rows[r.Kind], r)
		}
	}
	for k := range rows {
		slices.SortStableFunc(rows[k], func(a, b oplog.Record) int { return strings.Compare(a.StartedAt, b.StartedAt) })
	}
	for i := range calls {
		c := &calls[i]
		if !c.isKira() || len(rows[c.kind()]) == 0 {
			continue
		}
		r := rows[c.kind()][0]
		rows[c.kind()] = rows[c.kind()][1:]
		c.Op = &trialOp{Kind: r.Kind, Status: r.Status, DurationMs: r.DurationMs, Command: r.Command, Error: r.Error}
	}
	for _, k := range slices.Sorted(maps.Keys(rows)) {
		unmatched = append(unmatched, rows[k]...)
	}
	return unmatched
}

// trialDialog is a Notification a session raised: its type, its text and the tool call before it.
type trialDialog struct{ Type, Message, Tool string }

type trialCount struct{ Calls, Accepted, Refused int }

// trialInput is what a trial run hands the report.
type trialInput struct {
	Model     string
	Wall      time.Duration
	Stop      string
	Logs      []trialLog
	Ops       []oplog.Record
	Events    []adewire.TimelineEvent
	TaskDir   string
	StepsText string
	Dialogs   int
	Approvals int
	// DialogTexts are the Notifications the test saw, permission dialogs apart from idle nudges.
	DialogTexts []trialDialog
	Checklist   []string
	Notes       []string
}

// trialSummary is the analysed trial; the report renders it and the free fixture check reads it.
type trialSummary struct {
	Calls        []trialCall
	Tokens       map[string]int
	CostUSD      map[string]float64
	TotalUSD     float64
	TotalTokens  int
	ByAction     map[string]trialCount
	Refusals     []trialCall
	IdenticalDup []trialCall // same session, tool and args as an earlier call
	RetryAfter   []trialCall // identical retry straight after a refusal
	ToolSearchRe []string    // tools a session loaded twice
	Missed       []string    // checklist actions no call used
	NoOp         []trialCall // Kira calls with no op row
	UnmatchedOps []oplog.Record
	NoEvent      []string // action kinds with more accepted calls than events
	GateAnswers  int
	HandEdits    []trialCall
	StateEdits   []trialCall // hand edits of a file a state action covers
	KiraFaults   []string
}

func compactJSON(raw json.RawMessage) string {
	var v any
	if json.Unmarshal(raw, &v) != nil {
		return string(raw)
	}
	out, _ := json.Marshal(v)
	return string(out)
}

func analyzeTrial(in trialInput) trialSummary {
	s := trialSummary{Calls: trialCalls(in.Logs), Tokens: map[string]int{}, CostUSD: map[string]float64{}, ByAction: map[string]trialCount{}}
	s.UnmatchedOps = joinOps(s.Calls, in.Ops)
	for _, lg := range in.Logs {
		n := transcriptTokens(lg.Msgs)
		s.Tokens[lg.Name] += n
		usd := transcriptCost(lg.Msgs)
		s.CostUSD[lg.Name] += usd
		s.TotalUSD += usd
		s.TotalTokens += n
		s.GateAnswers += len(gateLines(lg.Msgs))
	}
	seen := map[string]bool{}
	loaded := map[string]bool{}
	var prev = map[string]trialCall{}
	accepted := map[string]int{}
	for _, c := range s.Calls {
		k := c.kind()
		n := s.ByAction[k]
		n.Calls++
		if c.Refused {
			n.Refused++
			s.Refusals = append(s.Refusals, c)
		} else {
			n.Accepted++
			if c.isKira() && c.Action != "" {
				if ek := trialEventKind(c.Action, c.Args); ek != "" {
					accepted[ek]++
				}
			}
		}
		s.ByAction[k] = n

		sig := c.Session + "|" + c.Tool + "|" + compactJSON(c.Args)
		if seen[sig] && c.Tool != "ToolSearch" {
			s.IdenticalDup = append(s.IdenticalDup, c)
		}
		seen[sig] = true
		if p, ok := prev[c.Session]; ok && p.Refused && p.Tool == c.Tool && compactJSON(p.Args) == compactJSON(c.Args) {
			s.RetryAfter = append(s.RetryAfter, c)
		}
		prev[c.Session] = c

		if c.Tool == "ToolSearch" {
			var a struct {
				Query string `json:"query"`
			}
			_ = json.Unmarshal(c.Args, &a)
			if names, ok := strings.CutPrefix(a.Query, "select:"); ok {
				for _, name := range strings.Split(names, ",") {
					key := c.Session + "|" + strings.TrimSpace(name)
					if loaded[key] {
						s.ToolSearchRe = append(s.ToolSearchRe, key)
					}
					loaded[key] = true
				}
			}
		}
		if c.isKira() && c.Op == nil {
			s.NoOp = append(s.NoOp, c)
		}
		if strings.HasPrefix(c.Result, "MCP error") {
			s.KiraFaults = append(s.KiraFaults, fmt.Sprintf("%s %s: %s", c.Session, c.kind(), tail(c.Result, 200)))
		}
		if c.Op != nil && c.Op.Status == oplog.StatusError && !c.IsError {
			s.KiraFaults = append(s.KiraFaults, fmt.Sprintf("%s %s: op row error %q on a call the agent saw succeed", c.Session, c.kind(), deref(c.Op.Error)))
		}
		if file := trialEditedFile(c, in.TaskDir); file != "" {
			s.HandEdits = append(s.HandEdits, c)
			if base := filepath.Base(file); base == "state.yaml" {
				s.StateEdits = append(s.StateEdits, c)
			}
		}
	}
	for _, name := range in.Checklist {
		if s.ByAction[name].Calls == 0 {
			s.Missed = append(s.Missed, name)
		}
	}
	events := map[string]int{}
	for _, e := range in.Events {
		events[e.Kind]++
	}
	for _, k := range slices.Sorted(maps.Keys(accepted)) {
		if accepted[k] > events[k] {
			s.NoEvent = append(s.NoEvent, fmt.Sprintf("%s: %d accepted calls, %d events", k, accepted[k], events[k]))
		}
	}
	for _, r := range s.UnmatchedOps {
		if r.Status == oplog.StatusError {
			s.KiraFaults = append(s.KiraFaults, fmt.Sprintf("op %s %s: error %q with no matching call", r.ID, r.Kind, deref(r.Error)))
		}
	}
	return s
}

func deref(p *string) string {
	if p == nil {
		return ""
	}
	return *p
}

var trialShellWrites = regexp.MustCompile(`>|\btee\b|\bsed\s+-i|\bmv\b|\bcp\b|\brm\b|\btouch\b`)

// trialEditedFile is the task-folder file a Write, Edit or Bash call touches, "" for any other
// call.
func trialEditedFile(c trialCall, taskDir string) string {
	if taskDir == "" {
		return ""
	}
	var in struct {
		FilePath string `json:"file_path"`
		Command  string `json:"command"`
	}
	_ = json.Unmarshal(c.Args, &in)
	switch c.Tool {
	case "Write", "Edit", "MultiEdit":
		if strings.HasPrefix(filepath.Clean(in.FilePath), taskDir) {
			return in.FilePath
		}
	case "Bash":
		if !trialShellWrites.MatchString(in.Command) {
			return ""
		}
		if i := strings.Index(in.Command, taskDir); i >= 0 {
			rest := in.Command[i:]
			if j := strings.IndexAny(rest, " \t\"'`;|&)"); j > 0 {
				rest = rest[:j]
			}
			return rest
		}
	}
	return ""
}

func (s trialSummary) markdown(in trialInput) string {
	var sb strings.Builder
	w := func(format string, a ...any) { fmt.Fprintf(&sb, format+"\n", a...) }
	w("# Agent trial")
	w("")
	w("model %s, wall %s, stop: %s", in.Model, in.Wall.Round(time.Second), in.Stop)
	w("")
	w("## Tokens")
	for _, name := range slices.Sorted(maps.Keys(s.Tokens)) {
		w("- %s: %d tokens, %.4f USD", name, s.Tokens[name], s.CostUSD[name])
	}
	w("- total: %d tokens, %.4f USD (transcript cost-state)", s.TotalTokens, s.TotalUSD)
	w("")
	w("## Calls per action")
	w("")
	for _, k := range slices.Sorted(maps.Keys(s.ByAction)) {
		n := s.ByAction[k]
		w("- %s: %d calls, %d accepted, %d refused", k, n.Calls, n.Accepted, n.Refused)
	}
	w("")
	w("## Refused calls")
	for _, c := range s.Refusals {
		w("- %s %s %s: %s", c.Session, c.ID, c.kind(), strings.ReplaceAll(tail(c.Result, 400), "\n", " / "))
	}
	w("")
	w("## Repeats")
	for _, c := range s.IdenticalDup {
		w("- identical call: %s %s %s", c.Session, c.ID, c.kind())
	}
	for _, c := range s.RetryAfter {
		w("- retry right after a refusal, same args: %s %s %s", c.Session, c.ID, c.kind())
	}
	for _, k := range s.ToolSearchRe {
		w("- ToolSearch loaded again: %s", k)
	}
	w("")
	w("## Checklist actions never called")
	w("%s", strings.Join(s.Missed, ", "))
	w("")
	w("## Kira and the timeline")
	for _, c := range s.NoOp {
		w("- call with no op row: %s %s %s", c.Session, c.ID, c.kind())
	}
	for _, r := range s.UnmatchedOps {
		w("- op row with no call: %s %s %s", r.ID, r.Kind, r.Status)
	}
	for _, line := range s.NoEvent {
		w("- no timeline event for %s", line)
	}
	for _, f := range s.KiraFaults {
		w("- fault: %s", f)
	}
	w("")
	w("## User side")
	w("- permission dialogs pressed: %d", in.Dialogs)
	w("- approvals answered: %d", in.Approvals)
	w("- stop gate answers (transcripts): %d", s.GateAnswers)
	w("")
	w("## Notifications")
	for _, d := range in.DialogTexts {
		kind := "idle"
		if d.Type == "permission_prompt" {
			kind = "permission dialog"
		}
		w("- %s (%s), after %s: %s", kind, d.Type, cmp.Or(d.Tool, "no tool call"), strings.ReplaceAll(d.Message, "\n", " / "))
	}
	w("")
	w("## Hand edits of task files")
	for _, c := range s.HandEdits {
		w("- %s %s %s %s", c.Session, c.ID, c.Tool, trialEditedFile(c, in.TaskDir))
	}
	for _, c := range s.StateEdits {
		w("- covers a state action: %s %s", c.Session, c.ID)
	}
	w("")
	if len(in.Notes) > 0 {
		w("## Notes")
		for _, n := range in.Notes {
			w("- %s", n)
		}
		w("")
	}
	w("## Final steps")
	w("```")
	w("%s", strings.TrimRight(in.StepsText, "\n"))
	w("```")
	return sb.String()
}

// writeTrialReport writes calls.jsonl and trial.md under dir; dir is never under docs/.
func writeTrialReport(dir string, in trialInput, s trialSummary) error {
	if err := os.MkdirAll(dir, 0o755); err != nil {
		return err
	}
	var lines strings.Builder
	for _, c := range s.Calls {
		raw, err := json.Marshal(c)
		if err != nil {
			return err
		}
		lines.Write(raw)
		lines.WriteByte('\n')
	}
	if err := os.WriteFile(filepath.Join(dir, "calls.jsonl"), []byte(lines.String()), 0o644); err != nil {
		return err
	}
	return os.WriteFile(filepath.Join(dir, "trial.md"), []byte(s.markdown(in)), 0o644)
}

func readTrialFixture(t *testing.T) trialInput {
	t.Helper()
	var logs []trialLog
	for _, name := range []string{"orchestrator", "agent"} {
		raw, err := os.ReadFile(filepath.Join("testdata", "agent-trial", name+".jsonl"))
		if err != nil {
			t.Fatal(err)
		}
		logs = append(logs, trialLog{Name: name, Msgs: parseStream(string(raw))})
	}
	raw, err := os.ReadFile(filepath.Join("testdata", "agent-trial", "ops.json"))
	if err != nil {
		t.Fatal(err)
	}
	var ops []oplog.Record
	if err := json.Unmarshal(raw, &ops); err != nil {
		t.Fatal(err)
	}
	return trialInput{
		Model: claudeModel, Logs: logs, Ops: ops, TaskDir: "/task",
		Checklist:   []string{"workflow.pick", "steps.set", "note.add"},
		DialogTexts: []trialDialog{{Type: "permission_prompt", Message: "Claude needs your permission to use Bash", Tool: "Bash"}, {Type: "idle_prompt", Message: "Claude is waiting for your input"}},
		Events:      []adewire.TimelineEvent{{Kind: adewire.EventStepsSet}},
	}
}

// TestAgentTrialReportServes builds the trial report from two synthetic transcripts and an op log:
// refusal pairing, identical-retry detection, gate-line count, the op-row join with a missing and
// an extra row, and a checklist miss. No claude, no cost.
func TestAgentTrialReportServes(t *testing.T) {
	in := readTrialFixture(t)
	s := analyzeTrial(in)
	if len(s.Calls) != 7 {
		t.Fatalf("calls = %d, want 7", len(s.Calls))
	}
	if got := s.ByAction["note.add"]; got != (trialCount{Calls: 2, Refused: 2}) {
		t.Fatalf("note.add = %+v, want 2 calls, both refused", got)
	}
	if got := s.ByAction["steps.set"]; got != (trialCount{Calls: 1, Accepted: 1}) {
		t.Fatalf("steps.set = %+v, want one accepted", got)
	}
	if len(s.Refusals) != 2 || !strings.Contains(s.Refusals[0].Result, "text is required") {
		t.Fatalf("refusals = %+v", s.Refusals)
	}
	if len(s.IdenticalDup) != 1 || len(s.RetryAfter) != 1 || s.RetryAfter[0].ID != "t3" {
		t.Fatalf("identical %d, retry after refusal %+v, want the t3 retry only", len(s.IdenticalDup), s.RetryAfter)
	}
	if len(s.ToolSearchRe) != 1 {
		t.Fatalf("repeated ToolSearch loads = %v, want one", s.ToolSearchRe)
	}
	if s.GateAnswers != 2 {
		t.Fatalf("gate answers = %d, want 2 (a string line and a text-block line)", s.GateAnswers)
	}
	if !slices.Equal(s.Missed, []string{"workflow.pick"}) {
		t.Fatalf("missed = %v, want workflow.pick", s.Missed)
	}
	if len(s.NoOp) != 1 || s.NoOp[0].Action != "step.finish" {
		t.Fatalf("calls with no op row = %+v, want the step.finish", s.NoOp)
	}
	if len(s.UnmatchedOps) != 1 || s.UnmatchedOps[0].Kind != "status.set" || len(s.KiraFaults) != 1 {
		t.Fatalf("unmatched ops %+v, faults %v, want the status.set error row", s.UnmatchedOps, s.KiraFaults)
	}
	if len(s.NoEvent) != 1 || !strings.HasPrefix(s.NoEvent[0], "step.finish") {
		t.Fatalf("no-event = %v, want step.finish", s.NoEvent)
	}
	if len(s.HandEdits) != 1 || len(s.StateEdits) != 1 {
		t.Fatalf("hand edits %d, state edits %d, want 1 and 1", len(s.HandEdits), len(s.StateEdits))
	}
	if s.TotalUSD < 0.2999 || s.TotalUSD > 0.3001 {
		t.Fatalf("total USD = %v, want 0.30", s.TotalUSD)
	}
	if s.TotalTokens != 620 || s.Calls[0].DurationMs != 1000 || s.Calls[0].Op == nil {
		t.Fatalf("tokens %d, first call %+v", s.TotalTokens, s.Calls[0])
	}
	dir := t.TempDir()
	if err := writeTrialReport(dir, in, s); err != nil {
		t.Fatal(err)
	}
	md, err := os.ReadFile(filepath.Join(dir, "trial.md"))
	if err != nil {
		t.Fatal(err)
	}
	for _, want := range []string{"permission dialog (permission_prompt), after Bash: Claude needs your permission to use Bash", "idle (idle_prompt), after no tool call"} {
		if !strings.Contains(string(md), want) {
			t.Fatalf("trial.md lacks %q:\n%s", want, md)
		}
	}
	for _, f := range []string{"calls.jsonl", "trial.md"} {
		if _, err := os.Stat(filepath.Join(dir, f)); err != nil {
			t.Fatal(err)
		}
	}
}
