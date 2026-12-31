package agentmcp

import (
	"context"
	"encoding/json"
	"fmt"
	"slices"
	"strings"
	"unicode/utf8"
)

// timeline.go: the state actions that write the task timeline. Validation is shape only; Kira never
// refuses a transition.

// Bounds on timeline action fields.
const (
	maxStepEntries = 50
	maxSubsteps    = 20
	maxStepName    = 80
	maxStepGoal    = 500
	maxReasonRunes = 1000
	maxWorkflow    = 200
)

// finishStatusSkipped is step.finish's status for a step left out; it needs a reason.
const finishStatusSkipped = "skipped"

// StepEntry is one entry of steps.set.
// A substep is the same shape one level down. State is empty, or one of entryStates; an omitted
// Steps keeps the entry's substeps, an empty one replaces them.
type StepEntry struct {
	Name   string       `json:"name"`
	Goal   string       `json:"goal,omitempty"`
	OnFail string       `json:"onFail,omitempty"`
	State  string       `json:"state,omitempty"`
	Reason string       `json:"reason,omitempty"`
	Steps  *[]StepEntry `json:"steps,omitempty"`
}

// EntrySkipped is the state that drops an entry from a list while keeping it visible.
const EntrySkipped = "skipped"

var entryStates = []string{"pending", "partial", "done", EntrySkipped}

// MessageResult lists the recipient sessions a message reached now and the names that wait for a
// session to open; Note says which of two same-named recipients got it.
type MessageResult struct {
	Delivered, Queued []string
	Note              string
}

// FinishStepArgs is one step.finish for the timeline: Name "" means the caller's current step,
// Outcome is done, failed or skipped.
type FinishStepArgs struct {
	Name    string
	Outcome string
	Reason  string
}

// stepEntries decodes and checks steps.set's list; the string is the refusal. At depth 0 an entry
// may carry substeps; a substep list has one level only.
func stepEntries(raw json.RawMessage, depth int, path string) ([]StepEntry, string) {
	var objs []map[string]json.RawMessage
	_ = json.Unmarshal(raw, &objs)
	limit := maxStepEntries
	if depth > 0 {
		limit = maxSubsteps
	}
	if len(objs) > limit {
		return nil, fmt.Sprintf("%s has at most %d entries.", path, limit)
	}
	fields := func(k string) bool {
		return k == "name" || k == "goal" || k == "onFail" || k == "state" || k == "reason" || k == "steps"
	}
	out := make([]StepEntry, 0, len(objs))
	seen := map[string]bool{}
	for i, o := range objs {
		at := fmt.Sprintf("%s[%d]", path, i)
		if stray := strayKeys(o, fields); len(stray) > 0 {
			return nil, fmt.Sprintf("%s has no field %s; use name, goal, onFail, state, reason, steps.", at, strings.Join(stray, ", "))
		}
		var e StepEntry
		for k, dst := range map[string]*string{"name": &e.Name, "goal": &e.Goal, "onFail": &e.OnFail, "state": &e.State, "reason": &e.Reason} {
			if v, ok := o[k]; ok && json.Unmarshal(v, dst) != nil {
				return nil, fmt.Sprintf("%s.%s must be a string.", at, k)
			}
		}
		e.Name, e.Goal, e.OnFail = strings.TrimSpace(e.Name), strings.TrimSpace(e.Goal), strings.TrimSpace(e.OnFail)
		e.State, e.Reason = strings.TrimSpace(e.State), strings.TrimSpace(e.Reason)
		switch n := utf8.RuneCountInString(e.Name); {
		case n == 0 || n > maxStepName:
			return nil, fmt.Sprintf("%s.name needs 1 to %d characters.", at, maxStepName)
		case seen[e.Name]:
			return nil, fmt.Sprintf("name %q is used twice in %s.", e.Name, path)
		case utf8.RuneCountInString(e.OnFail) > maxStepName:
			return nil, fmt.Sprintf("%s.onFail has at most %d characters.", at, maxStepName)
		case tooLong(at+".goal", e.Goal, maxStepGoal) != "":
			return nil, tooLong(at+".goal", e.Goal, maxStepGoal)
		case tooLong(at+".reason", e.Reason, maxReasonRunes) != "":
			return nil, tooLong(at+".reason", e.Reason, maxReasonRunes)
		case e.State != "" && !slices.Contains(entryStates, e.State):
			return nil, fmt.Sprintf("%s.state is one of %s.", at, strings.Join(entryStates, ", "))
		}
		if sub, ok := o["steps"]; ok {
			if depth > 0 {
				return nil, fmt.Sprintf("%s.steps: substeps have one level only.", at)
			}
			list, msg := stepEntries(sub, depth+1, at+".steps")
			if msg != "" {
				return nil, msg
			}
			e.Steps = &list
		}
		seen[e.Name] = true
		out = append(out, e)
	}
	return out, ""
}

// tooLong refuses text over max runes, naming the limit, the length and the text.
func tooLong(field string, v string, max int) string {
	if n := utf8.RuneCountInString(v); n > max {
		return fmt.Sprintf("%s is %d characters, at most %d: %q", field, n, max, v)
	}
	return ""
}

// stepDecisions are the answers step.decide takes.
var stepDecisions = []string{"accept", "sendBack", "skip", "divergence"}

// timelineState runs steps.set, step.enter, step.goto, step.decide, workflow.pick, status.set,
// note.add and message.send.
func (s *Server) timelineState(ctx context.Context, call SpaceCall, d stateCallArgs) stateOutcome {
	reason := strings.TrimSpace(d.raw("reason"))
	if msg := tooLong("reason", reason, maxReasonRunes); msg != "" {
		return stateBad(d, msg)
	}
	switch d.action {
	case "steps.set":
		return s.stepsSet(ctx, call, d)
	case "step.enter":
		return s.stepEnter(ctx, call, d)
	case "step.goto":
		return s.stepGoto(ctx, call, d, reason)
	case "step.decide":
		return s.stepDecide(ctx, call, d, reason)
	case "workflow.pick":
		return s.workflowPick(ctx, call, d, reason)
	case "status.set":
		return s.statusSet(ctx, call, d, reason)
	case "note.add":
		return s.noteAdd(ctx, call, d)
	default: // message.send
		return s.messageSend(ctx, call, d)
	}
}

func withNote(msg, note string) string {
	if note == "" {
		return msg
	}
	return msg + " " + note
}

func stateBad(d stateCallArgs, msg string) stateOutcome {
	return oneOut(invalidItem(d.action, msg), "")
}

func stateDone(id, msg string) stateOutcome {
	return oneOut(Item{ID: id, Status: StatusDone, Message: msg}, "")
}

// stepNameBad is the refusal for a step name outside 1 to maxStepName characters, "" when valid.
func stepNameBad(field, v string) string {
	if n := utf8.RuneCountInString(v); n == 0 || n > maxStepName {
		return fmt.Sprintf("%s needs 1 to %d characters.", field, maxStepName)
	}
	return ""
}

func (s *Server) stepsSet(ctx context.Context, call SpaceCall, d stateCallArgs) stateOutcome {
	// A step agent's list is its own step's substeps, one level.
	depth, noun := 0, "steps"
	if call.Role != RoleOrchestrator {
		depth, noun = 1, "substeps"
	}
	steps, msg := stepEntries(d.fields["steps"], depth, "steps")
	if msg != "" {
		return stateBad(d, msg)
	}
	block, err := s.space.SetSteps(ctx, call, steps)
	if err != nil {
		return oneOut(stateFail(d.action, "steps", err), "")
	}
	return stateDone("steps", fmt.Sprintf("%d %s.\n%s", len(steps), noun, block))
}

func (s *Server) stepEnter(ctx context.Context, call SpaceCall, d stateCallArgs) stateOutcome {
	name := d.str("name")
	if msg := stepNameBad("name", name); msg != "" {
		return stateBad(d, msg)
	}
	block, err := s.space.EnterStep(ctx, call, name)
	if err != nil {
		return oneOut(stateFail(d.action, name, err), "")
	}
	return stateDone(name, "Entered.\n"+block)
}

func (s *Server) stepGoto(ctx context.Context, call SpaceCall, d stateCallArgs, reason string) stateOutcome {
	to := d.str("to")
	if msg := stepNameBad("to", to); msg != "" {
		return stateBad(d, msg)
	}
	block, err := s.space.GotoStep(ctx, call, to, reason)
	if err != nil {
		return oneOut(stateFail(d.action, to, err), "")
	}
	return stateDone(to, "Moved.\n"+block)
}

func (s *Server) stepDecide(ctx context.Context, call SpaceCall, d stateCallArgs, reason string) stateOutcome {
	name, decision := d.str("name"), d.str("decision")
	if msg := stepNameBad("name", name); msg != "" {
		return stateBad(d, msg)
	}
	if !slices.Contains(stepDecisions, decision) {
		return stateBad(d, "decision is one of "+strings.Join(stepDecisions, ", ")+".")
	}
	block, err := s.space.DecideStep(ctx, call, name, decision, reason)
	if err != nil {
		return oneOut(stateFail(d.action, name, err), "")
	}
	return stateDone(name, "Decided.\n"+block)
}

func (s *Server) workflowPick(ctx context.Context, call SpaceCall, d stateCallArgs, reason string) stateOutcome {
	wf := d.str("workflow")
	if wf == "" {
		return stateBad(d, "workflow needs text.")
	}
	if msg := tooLong("workflow", wf, maxWorkflow); msg != "" {
		return stateBad(d, msg)
	}
	if err := s.space.PickWorkflow(ctx, call, wf, reason); err != nil {
		return oneOut(stateFail(d.action, wf, err), "")
	}
	return stateDone(wf, "Recorded.")
}

func (s *Server) statusSet(ctx context.Context, call SpaceCall, d stateCallArgs, reason string) stateOutcome {
	text := strings.TrimSpace(d.raw("text"))
	if err := s.space.SetStatus(ctx, call, text, reason); err != nil {
		return oneOut(stateFail(d.action, "status", err), "")
	}
	if text == "" {
		return stateDone("status", "Status cleared.")
	}
	return stateDone("status", fmt.Sprintf("Status: %s.", text))
}

func (s *Server) noteAdd(ctx context.Context, call SpaceCall, d stateCallArgs) stateOutcome {
	text := d.raw("text")
	if strings.TrimSpace(text) == "" || len(text) > MaxNoteBytes {
		return stateBad(d, fmt.Sprintf("text needs 1 to %d bytes.", MaxNoteBytes))
	}
	if err := s.space.RecordNote(ctx, call, text); err != nil {
		return oneOut(stateFail(d.action, "note", err), "")
	}
	return stateDone("note", "Saved.")
}

func (s *Server) messageSend(ctx context.Context, call SpaceCall, d stateCallArgs) stateOutcome {
	to, text := d.str("to"), d.raw("text")
	if to == "" || strings.TrimSpace(text) == "" || len(text) > MaxMessageBytes {
		return stateBad(d, fmt.Sprintf("to is a recipient; text needs 1 to %d bytes.", MaxMessageBytes))
	}
	res, err := s.space.SendMessage(ctx, call, to, text, d.str("branch"))
	if err != nil {
		return oneOut(stateFail(d.action, to, err), "")
	}
	if len(res.Queued) > 0 {
		return oneOut(Item{ID: to, Status: StatusPending, Message: withNote("Queued for "+strings.Join(res.Queued, ", ")+
			": no session is open; the next session gets it when it starts.", res.Note)}, "")
	}
	if to == "user" {
		return stateDone(to, "Sent.")
	}
	return stateDone(to, withNote("Sent: an idle session gets it now, a busy one at its turn end.", res.Note))
}
