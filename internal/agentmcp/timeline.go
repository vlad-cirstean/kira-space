package agentmcp

import (
	"context"
	"encoding/json"
	"fmt"
	"strings"
	"unicode/utf8"
)

// timeline.go: the state actions that write the task timeline. Validation is shape only; Kira never
// refuses a transition.

// Bounds on timeline action fields.
const (
	maxStepEntries = 50
	maxStepName    = 80
	maxStepGoal    = 500
	maxReasonRunes = 1000
	maxWorkflow    = 200
)

// finishStatusSkipped is step.finish's status for a step left out; it needs a reason.
const finishStatusSkipped = "skipped"

// StepEntry is one entry of steps.set.
type StepEntry struct {
	Name   string `json:"name"`
	Goal   string `json:"goal,omitempty"`
	OnFail string `json:"onFail,omitempty"`
}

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

// stepEntries decodes and checks steps.set's list; the string is the refusal.
func stepEntries(raw json.RawMessage) ([]StepEntry, string) {
	var objs []map[string]json.RawMessage
	_ = json.Unmarshal(raw, &objs)
	if len(objs) > maxStepEntries {
		return nil, fmt.Sprintf("steps has at most %d entries.", maxStepEntries)
	}
	out := make([]StepEntry, 0, len(objs))
	seen := map[string]bool{}
	for i, o := range objs {
		if stray := strayKeys(o, func(k string) bool { return k == "name" || k == "goal" || k == "onFail" }); len(stray) > 0 {
			return nil, fmt.Sprintf("steps[%d] has no field %s; use name, goal, onFail.", i, strings.Join(stray, ", "))
		}
		var e StepEntry
		for k, dst := range map[string]*string{"name": &e.Name, "goal": &e.Goal, "onFail": &e.OnFail} {
			if v, ok := o[k]; ok && json.Unmarshal(v, dst) != nil {
				return nil, fmt.Sprintf("steps[%d].%s must be a string.", i, k)
			}
		}
		e.Name, e.Goal, e.OnFail = strings.TrimSpace(e.Name), strings.TrimSpace(e.Goal), strings.TrimSpace(e.OnFail)
		switch n := utf8.RuneCountInString(e.Name); {
		case n == 0 || n > maxStepName:
			return nil, fmt.Sprintf("steps[%d].name needs 1 to %d characters.", i, maxStepName)
		case seen[e.Name]:
			return nil, fmt.Sprintf("step name %q is used twice.", e.Name)
		case utf8.RuneCountInString(e.Goal) > maxStepGoal:
			return nil, fmt.Sprintf("steps[%d].goal has at most %d characters.", i, maxStepGoal)
		case utf8.RuneCountInString(e.OnFail) > maxStepName:
			return nil, fmt.Sprintf("steps[%d].onFail has at most %d characters.", i, maxStepName)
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

// timelineState runs steps.set, step.enter, step.goto, workflow.pick, status.set, note.add and
// message.send.
func (s *Server) timelineState(ctx context.Context, call SpaceCall, d stateCallArgs) stateOutcome {
	bad := func(msg string) stateOutcome { return oneOut(invalidItem(d.action, msg), "") }
	done := func(id, msg string) stateOutcome { return oneOut(Item{ID: id, Status: StatusDone, Message: msg}, "") }
	reason := strings.TrimSpace(d.raw("reason"))
	if msg := tooLong("reason", reason, maxReasonRunes); msg != "" {
		return bad(msg)
	}
	switch d.action {
	case "steps.set":
		steps, msg := stepEntries(d.fields["steps"])
		if msg != "" {
			return bad(msg)
		}
		block, err := s.space.SetSteps(ctx, call, steps)
		if err != nil {
			return oneOut(stateFail(d.action, "steps", err), "")
		}
		return done("steps", fmt.Sprintf("%d steps.\n%s", len(steps), block))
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
		res, err := s.space.SendMessage(ctx, call, to, text)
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
