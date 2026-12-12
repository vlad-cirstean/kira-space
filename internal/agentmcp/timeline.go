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

// StatusResult is the task status status.set resolved.
type StatusResult struct{ ID, Name string }

// MessageResult lists the recipient sessions a message reached now and the names that wait for a
// session to open.
type MessageResult struct{ Delivered, Queued []string }

// FinishStepArgs is one step.finish for the timeline: Name "" means the caller's current step,
// Outcome is done, failed or skipped, Run says a run's finish already ended the run.
type FinishStepArgs struct {
	Name    string
	Outcome string
	Reason  string
	Run     bool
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
		case utf8.RuneCountInString(e.Goal) > maxStepGoal:
			return nil, fmt.Sprintf("%s.goal has at most %d characters.", at, maxStepGoal)
		case utf8.RuneCountInString(e.OnFail) > maxStepName:
			return nil, fmt.Sprintf("%s.onFail has at most %d characters.", at, maxStepName)
		case utf8.RuneCountInString(e.Reason) > maxReasonRunes:
			return nil, fmt.Sprintf("%s.reason has at most %d characters.", at, maxReasonRunes)
		case e.State != "" && !slices.Contains(entryStates, e.State):
			return nil, fmt.Sprintf("%s.state is one of %s.", at, strings.Join(entryStates, ", "))
		case e.State == EntrySkipped && e.Reason == "":
			return nil, fmt.Sprintf("%s is skipped: give a reason.", at)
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

func tooLong(field string, v string, max int) string {
	if utf8.RuneCountInString(v) > max {
		return fmt.Sprintf("%s has at most %d characters.", field, max)
	}
	return ""
}

// stepDecisions are the answers step.decide takes.
var stepDecisions = []string{"accept", "sendBack", "skip", "divergence"}

// timelineState runs steps.set, step.enter, step.goto, step.decide, workflow.pick, status.set,
// note.add and message.send.
func (s *Server) timelineState(ctx context.Context, call SpaceCall, d stateCallArgs) stateOutcome {
	bad := func(msg string) stateOutcome { return oneOut(invalidItem(d.action, msg), "") }
	done := func(id, msg string) stateOutcome { return oneOut(Item{ID: id, Status: StatusDone, Message: msg}, "") }
	reason := strings.TrimSpace(d.raw("reason"))
	if msg := tooLong("reason", reason, maxReasonRunes); msg != "" {
		return bad(msg)
	}
	switch d.action {
	case "steps.set":
		// A step agent's list is its own step's substeps, one level.
		depth, noun := 0, "steps"
		if call.Role != RoleOrchestrator {
			depth, noun = 1, "substeps"
		}
		steps, msg := stepEntries(d.fields["steps"], depth, "steps")
		if msg != "" {
			return bad(msg)
		}
		block, err := s.space.SetSteps(ctx, call, steps)
		if err != nil {
			return oneOut(stateFail(d.action, "steps", err), "")
		}
		return done("steps", fmt.Sprintf("%d %s.\n%s", len(steps), noun, block))
	case "step.enter":
		name := d.str("name")
		if n := utf8.RuneCountInString(name); n == 0 || n > maxStepName {
			return bad(fmt.Sprintf("name needs 1 to %d characters.", maxStepName))
		}
		block, err := s.space.EnterStep(ctx, call, name)
		if err != nil {
			return oneOut(stateFail(d.action, name, err), "")
		}
		return done(name, "Entered.\n"+block)
	case "step.goto":
		to := d.str("to")
		if n := utf8.RuneCountInString(to); n == 0 || n > maxStepName {
			return bad(fmt.Sprintf("to needs 1 to %d characters.", maxStepName))
		}
		if reason == "" {
			return bad("reason is required: say why you move there.")
		}
		block, err := s.space.GotoStep(ctx, call, to, reason)
		if err != nil {
			return oneOut(stateFail(d.action, to, err), "")
		}
		return done(to, "Moved.\n"+block)
	case "step.decide":
		name, decision := d.str("name"), d.str("decision")
		if n := utf8.RuneCountInString(name); n == 0 || n > maxStepName {
			return bad(fmt.Sprintf("name needs 1 to %d characters.", maxStepName))
		}
		if !slices.Contains(stepDecisions, decision) {
			return bad("decision is one of " + strings.Join(stepDecisions, ", ") + ".")
		}
		if reason == "" {
			return bad("reason is required: say why you decide so.")
		}
		block, err := s.space.DecideStep(ctx, call, name, decision, reason)
		if err != nil {
			return oneOut(stateFail(d.action, name, err), "")
		}
		return done(name, "Decided.\n"+block)
	case "workflow.pick":
		wf := d.str("workflow")
		if n := utf8.RuneCountInString(wf); n == 0 || n > maxWorkflow {
			return bad(fmt.Sprintf("workflow needs 1 to %d characters.", maxWorkflow))
		}
		if err := s.space.PickWorkflow(ctx, call, wf, reason); err != nil {
			return oneOut(stateFail(d.action, wf, err), "")
		}
		return done(wf, "Recorded.")
	case "status.set":
		res, err := s.space.SetStatus(ctx, call, d.str("status"), reason)
		if err != nil {
			return oneOut(stateFail(d.action, "status", err), "")
		}
		return done(res.ID, fmt.Sprintf("Status is %s.", res.Name))
	case "note.add":
		text := d.raw("text")
		if strings.TrimSpace(text) == "" || len(text) > MaxHandoverBytes {
			return bad("text needs 1 to 16384 bytes.")
		}
		if err := s.space.RecordNote(ctx, call, text); err != nil {
			return oneOut(stateFail(d.action, "note", err), "")
		}
		return done("note", "Saved.")
	default: // message.send
		to, text := d.str("to"), d.raw("text")
		if to == "" || strings.TrimSpace(text) == "" || len(text) > MaxHandoverBytes {
			return bad("to is a recipient; text needs 1 to 16384 bytes.")
		}
		res, err := s.space.SendMessage(ctx, call, to, text, d.str("branch"))
		if err != nil {
			return oneOut(stateFail(d.action, to, err), "")
		}
		if len(res.Queued) > 0 {
			return oneOut(Item{ID: to, Status: StatusPending, Message: "Queued for " + strings.Join(res.Queued, ", ") +
				": no open session takes it now; it is delivered at that session's next turn end."}, "")
		}
		return done(to, "Delivered at the next turn end.")
	}
}
