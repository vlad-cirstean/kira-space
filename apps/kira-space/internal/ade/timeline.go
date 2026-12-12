package ade

import (
	"context"
	"encoding/json"
	"fmt"
	"log/slog"
	"slices"
	"strconv"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/ids"
)

// timeline.go: the append-only task timeline. Kira records what the orchestrator and step agents
// report and derives the step rail from it; it never refuses a transition.

// maxTimelineEvents is how many of the newest events the wire carries; derivation reads all.
const maxTimelineEvents = 1000

// eventData is the JSON object stored in ade_task_events.data; each kind uses a few fields.
type eventData struct {
	Steps    []adewire.StepListEntry `json:"steps,omitempty"`
	Step     string                  `json:"step,omitempty"`
	From     string                  `json:"from,omitempty"`
	To       string                  `json:"to,omitempty"`
	Outcome  string                  `json:"outcome,omitempty"`
	Reason   string                  `json:"reason,omitempty"`
	Workflow string                  `json:"workflow,omitempty"`
	Status   string                  `json:"status,omitempty"`
	Text     string                  `json:"text,omitempty"`
}

// eventActor is who wrote an event.
type eventActor struct{ role, session, name string }

var kiraActor = eventActor{role: model.AdeActorKira}

func newEvent(taskID, kind string, a eventActor, d eventData, at int64) (model.AdeTaskEvent, error) {
	raw, err := json.Marshal(d)
	if err != nil {
		return model.AdeTaskEvent{}, fmt.Errorf("ade: encode %s event: %w", kind, err)
	}
	return model.AdeTaskEvent{ID: ids.NewID(), TaskID: taskID, At: at, Kind: kind, ActorRole: a.role, ActorSession: a.session, ActorName: a.name, Data: string(raw)}, nil
}

// appendEvent stores one event and tells the board; the caller holds the task mutex.
func (b *TaskBoard) appendEvent(taskID, kind string, a eventActor, d eventData) error {
	ev, err := newEvent(taskID, kind, a, d, b.deps.Now().UnixMilli())
	if err != nil {
		return err
	}
	if err := b.deps.Tasks.AppendEvent(ev); err != nil {
		return err
	}
	b.notifyBoardWith(taskChanged(taskID))
	return nil
}

func decodeEvent(e model.AdeTaskEvent) adewire.TimelineEvent {
	var d eventData
	_ = json.Unmarshal([]byte(e.Data), &d)
	return adewire.TimelineEvent{
		ID: e.ID, TaskID: e.TaskID, At: e.At, Kind: e.Kind,
		Actor: adewire.TimelineActor{Role: e.ActorRole, SessionID: e.ActorSession, Name: e.ActorName},
		Steps: d.Steps, Step: d.Step, From: d.From, To: d.To, Outcome: d.Outcome, Reason: d.Reason,
		Workflow: d.Workflow, Status: d.Status, Text: d.Text, DeliveredAt: e.DeliveredAt,
	}
}

// timelineView is what deriveTimeline reads out of the events.
type timelineView struct {
	events  []adewire.TimelineEvent
	steps   []adewire.TimelineStep
	current string
	// status is the latest status.set; orchStatus says the orchestrator set one itself, which stops
	// Kira's default statuses.
	status       string
	orchStatus   bool
	enters       int
	hasStepsList bool
}

// inUse reports that the orchestrator already uses the step list or step marks.
func (v timelineView) inUse() bool { return v.hasStepsList || v.enters > 0 }

// pending reports a step still to do: pending or added.
func (v timelineView) pending() bool {
	return slices.ContainsFunc(v.steps, func(s adewire.TimelineStep) bool {
		return s.Mark == adewire.MarkPending || s.Mark == adewire.MarkAdded
	})
}

// routeState is the part of the derivation the declared route reads.
type routeState struct {
	list     []adewire.StepListEntry
	outcomes map[string]string
	last     string
}

// declared is the step the route names after rs.last: the next list entry once it is done, skipped
// or unfinished, its onFail once failed. ok is false without a declared route.
func (rs routeState) declared() (string, bool) {
	i := slices.IndexFunc(rs.list, func(e adewire.StepListEntry) bool { return e.Name == rs.last })
	if rs.last == "" || i < 0 {
		return "", false
	}
	if rs.outcomes[rs.last] == model.AdeOutcomeFailed {
		if f := rs.list[i].OnFail; f != "" {
			return f, true
		}
		return "", false
	}
	if i+1 < len(rs.list) {
		return rs.list[i+1].Name, true
	}
	return "", false
}

// deriveTimeline folds the events into the rail, the current step and the status.
func deriveTimeline(rows []model.AdeTaskEvent) timelineView {
	var v timelineView
	rs := routeState{outcomes: map[string]string{}}
	repeats := map[string]int{}
	firstSeen := map[string]int{}
	var entered []string
	firstEnter := -1
	see := func(name string, i int) {
		if _, ok := firstSeen[name]; !ok {
			firstSeen[name] = i
		}
	}
	v.events = make([]adewire.TimelineEvent, len(rows))
	for i, row := range rows {
		ev := decodeEvent(row)
		switch ev.Kind {
		case adewire.EventStepsSet:
			rs.list, v.hasStepsList = ev.Steps, true
			for _, e := range ev.Steps {
				see(e.Name, i)
			}
		case adewire.EventStepEnter, adewire.EventStepGoto:
			target := cmpNonEmpty(ev.Step, ev.To)
			if next, ok := rs.declared(); ok && next != target {
				ev.OffRoute = true
			}
			if ev.Kind == adewire.EventStepEnter {
				v.enters++
				if firstEnter < 0 {
					firstEnter = i
				}
			}
			see(target, i)
			repeats[target]++
			if !slices.Contains(entered, target) {
				entered = append(entered, target)
			}
			rs.last, v.current = target, target
		case adewire.EventStepFinish:
			if ev.Step == "" {
				_, ev.OffRoute = rs.declared()
				break
			}
			rs.outcomes[ev.Step] = ev.Outcome
			if v.current == ev.Step {
				v.current = ""
			}
			rs.last = ev.Step
		case adewire.EventStatusSet:
			v.status = ev.Status
			if ev.Actor.Role == model.AdeActorOrchestrator {
				v.orchStatus = true
			}
		}
		v.events[i] = ev
	}
	v.steps = railSteps(rs, entered, repeats, firstSeen, firstEnter, v.current)
	return v
}

// railSteps is the latest list, then entered names it lacks in first-entry order; the mark of a
// step is current, else its latest outcome, else added, else pending.
func railSteps(rs routeState, entered []string, repeats, firstSeen map[string]int, firstEnter int, current string) []adewire.TimelineStep {
	steps := make([]adewire.TimelineStep, 0, len(rs.list)+len(entered))
	add := func(e adewire.StepListEntry) {
		s := adewire.TimelineStep{Name: e.Name, Goal: e.Goal, OnFail: e.OnFail, Repeats: repeats[e.Name], Mark: adewire.MarkPending}
		switch out := rs.outcomes[e.Name]; {
		case e.Name == current:
			s.Mark = adewire.MarkCurrent
		case out != "":
			s.Mark = out
		case firstEnter >= 0 && firstSeen[e.Name] > firstEnter:
			s.Mark = adewire.MarkAdded
		}
		steps = append(steps, s)
	}
	for _, e := range rs.list {
		add(e)
	}
	for _, name := range entered {
		if !slices.ContainsFunc(rs.list, func(e adewire.StepListEntry) bool { return e.Name == name }) {
			add(adewire.StepListEntry{Name: name})
		}
	}
	return steps
}

var stepMarkText = map[string]string{
	adewire.MarkCurrent: "[>]", adewire.MarkDone: "[x]", adewire.MarkFailed: "[!]",
	adewire.MarkSkipped: "[-]", adewire.MarkAdded: "[+]", adewire.MarkPending: "[ ]",
}

// FormatSteps is the one canonical step-list text: a line per step with mark, number, name, repeat
// count and declared failure route.
func FormatSteps(steps []adewire.TimelineStep) string {
	if len(steps) == 0 {
		return "No steps yet."
	}
	lines := make([]string, len(steps))
	for i, s := range steps {
		line := stepMarkText[s.Mark] + " " + strconv.Itoa(i+1) + " " + s.Name
		if s.Repeats > 1 {
			line += "  x" + strconv.Itoa(s.Repeats)
		}
		if s.OnFail != "" {
			line += "  (if fails: " + s.OnFail + ")"
		}
		lines[i] = line
	}
	return strings.Join(lines, "\n")
}

func (b *TaskBoard) timelineOf(taskID string) (timelineView, error) {
	rows, err := b.deps.Tasks.Events(taskID)
	if err != nil {
		return timelineView{}, err
	}
	return deriveTimeline(rows), nil
}

// stepsBlock is the canonical step text of a task that has a step list, else "".
func (b *TaskBoard) stepsBlock(taskID string) string {
	v, err := b.timelineOf(taskID)
	if err != nil || len(v.steps) == 0 {
		return ""
	}
	return FormatSteps(v.steps)
}

// Timeline implements the timeline read: the newest events and the rail derived from all of them.
func (b *TaskBoard) Timeline(_ context.Context, taskID string) (adewire.TaskTimeline, error) {
	t, err := b.deps.Tasks.GetTask(taskID)
	if err != nil {
		return adewire.TaskTimeline{}, err
	}
	v, err := b.timelineOf(taskID)
	if err != nil {
		return adewire.TaskTimeline{}, err
	}
	needs, err := b.deps.Tasks.NeedsYou([]string{taskID})
	if err != nil {
		return adewire.TaskTimeline{}, err
	}
	events := v.events
	if len(events) > maxTimelineEvents {
		events = events[len(events)-maxTimelineEvents:]
	}
	return adewire.TaskTimeline{
		Events: events, Steps: v.steps, StepsText: FormatSteps(v.steps), Current: v.current,
		StatusID: cmpNonEmpty(v.status, t.StatusID), NeedsYou: needs[taskID],
	}, nil
}

// applyNeedsYou sets the needs-you flag of each task with one grouped query.
func (b *TaskBoard) applyNeedsYou(tasks []adewire.Task) {
	if len(tasks) == 0 {
		return
	}
	taskIDs := make([]string, len(tasks))
	for i, t := range tasks {
		taskIDs[i] = t.ID
	}
	needs, err := b.deps.Tasks.NeedsYou(taskIDs)
	if err != nil {
		slog.Warn("ade board: needs you", "scope", "ade", "err", err)
		return
	}
	for i := range tasks {
		tasks[i].NeedsYou = needs[tasks[i].ID]
	}
}
