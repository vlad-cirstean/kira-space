package ade

import (
	"cmp"
	"context"
	"encoding/json"
	"fmt"
	"log/slog"
	"slices"
	"strconv"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/taskfiles"
	"github.com/kirathecat/kira-studio/internal/ids"
)

// timeline.go: the append-only task timeline. Kira records what the orchestrator and step agents
// report and derives the step rail from it; it never refuses a transition.

// maxTimelineEvents is how many of the newest events the wire carries; derivation reads all.
const maxTimelineEvents = 1000

// eventData is the JSON object stored in ade_task_events.data; each kind uses a few fields.
type eventData struct {
	Steps     []adewire.StepListEntry `json:"steps,omitempty"`
	Step      string                  `json:"step,omitempty"`
	From      string                  `json:"from,omitempty"`
	To        string                  `json:"to,omitempty"`
	Outcome   string                  `json:"outcome,omitempty"`
	Reason    string                  `json:"reason,omitempty"`
	Workflow  string                  `json:"workflow,omitempty"`
	Status    string                  `json:"status,omitempty"`
	WaitingOn string                  `json:"waitingOn,omitempty"`
	Text      string                  `json:"text,omitempty"`
	Decision  string                  `json:"decision,omitempty"`
	FinishOf  string                  `json:"finishOf,omitempty"`
	Spawn     *adewire.Spawned        `json:"spawn,omitempty"`
	Request   string                  `json:"request,omitempty"`
	BranchID  string                  `json:"branchId,omitempty"`
	Branch    string                  `json:"branch,omitempty"`
	Attempt   int                     `json:"attempt,omitempty"`
	Count     int                     `json:"count,omitempty"`
	Reminder  string                  `json:"reminder,omitempty"`
	Cause     string                  `json:"cause,omitempty"`
	ChildID   string                  `json:"childId,omitempty"`
	Title     string                  `json:"title,omitempty"`
	Agent     string                  `json:"agent,omitempty"`
	Tool      string                  `json:"tool,omitempty"`
	Resumed   bool                    `json:"resumed,omitempty"`
	Ended     string                  `json:"ended,omitempty"`
	Code      int                     `json:"code,omitempty"`
	Number    int                     `json:"number,omitempty"`
	// Path, Prior, After and Stale describe an auto.accept of a task file; UndoOf names the
	// auto.accept an auto.undo reverts. Prior and After never reach the wire.
	Path    string                 `json:"path,omitempty"`
	Prior   []taskfiles.BlobRef    `json:"prior,omitempty"`
	After   []taskfiles.BlobRef    `json:"after,omitempty"`
	Stale   bool                   `json:"stale,omitempty"`
	UndoOf  string                 `json:"undoOf,omitempty"`
	Op      string                 `json:"op,omitempty"`
	Target  string                 `json:"target,omitempty"`
	Sandbox *adewire.LaunchSandbox `json:"sandbox,omitempty"`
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
		Workflow: d.Workflow, Status: d.Status, WaitingOn: d.WaitingOn, Text: d.Text, DeliveredAt: e.DeliveredAt,
		Decision: d.Decision, FinishOf: d.FinishOf, Spawn: d.Spawn,
		Request: d.Request, BranchID: d.BranchID, Branch: d.Branch, Attempt: d.Attempt,
		Count: d.Count, Reminder: d.Reminder, Cause: d.Cause, ChildID: d.ChildID, Title: d.Title, Path: d.Path, Stale: d.Stale,
		Undoable: len(d.Prior) > 0, UndoOf: d.UndoOf,
		Op: d.Op, Target: d.Target, Sandbox: d.Sandbox,
		Agent: d.Agent, Tool: d.Tool, Resumed: d.Resumed, Ended: d.Ended, Code: d.Code, Number: d.Number,
	}
}

// timelineView is what deriveTimeline reads out of the events.
type timelineView struct {
	events  []adewire.TimelineEvent
	steps   []adewire.TimelineStep
	current string
	// listed names the entries of the orchestrator's latest list, the ones a replacement must keep.
	listed []string
	// status and waitingOn are the text of the latest status.set.
	status    string
	waitingOn string
	// statusAt is the At of the latest status.set, currentAt the At of the event that made current
	// current; 0 when none.
	statusAt, currentAt int64
	enters              int
	hasStepsList        bool
	// closed and total count the substeps of every step; closed is done or skipped.
	closed, total int
	// picked is the latest workflow.pick value.
	picked string
}

// inUse reports that the orchestrator already uses the step list or step marks.
func (v timelineView) inUse() bool { return v.hasStepsList || v.enters > 0 }

// undecided names the steps whose newest forwarded finish was delivered and no later decision on
// the same step answers, in event order. A decision binds to the step's newest step-session finish,
// forwarded or not, so any later decision on the step answers every earlier forwarded finish. Only
// a step session's finish is forwarded, so the orchestrator's own never counts.
func (v timelineView) undecided() []string {
	forwarded := map[string]bool{}
	delivered := map[string]bool{}
	for _, ev := range v.events {
		if ev.Kind == adewire.EventMessage && ev.FinishOf != "" {
			forwarded[ev.FinishOf] = true
			if ev.DeliveredAt > 0 {
				delivered[ev.FinishOf] = true
			}
		}
	}
	// open maps a step to its newest forwarded finish id; a decision on the step removes it.
	open := map[string]string{}
	for _, ev := range v.events {
		switch {
		case ev.Kind == adewire.EventStepFinish && ev.Decision == "" && forwarded[ev.ID]:
			open[ev.Step] = ev.ID
		case ev.Decision != "":
			// sendBack is a goto naming the step in To; the others name it in Step.
			delete(open, cmp.Or(ev.Step, ev.To))
		}
	}
	var out []string
	for _, ev := range v.events {
		if ev.Kind == adewire.EventStepFinish && ev.Decision == "" && open[ev.Step] == ev.ID && delivered[ev.ID] && !slices.Contains(out, ev.Step) {
			out = append(out, ev.Step)
		}
	}
	return out
}

// pending reports a step still to do: pending, partial or added.
func (v timelineView) pending() bool {
	return slices.ContainsFunc(v.steps, func(s adewire.TimelineStep) bool {
		return s.Mark == adewire.MarkPending || s.Mark == adewire.MarkAdded || s.Mark == adewire.MarkPartial
	})
}

// substepNames is the names of a step's substeps on the rail.
func (v timelineView) substepNames(step string) []string {
	var names []string
	for _, s := range v.steps {
		if s.Name == step {
			for _, c := range s.Steps {
				names = append(names, c.Name)
			}
		}
	}
	return names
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

// stepNode is one step or substep while the events fold: state is the latest state a list or a
// finish gave it.
type stepNode struct {
	name, goal, onFail, state, reason string
	divergence                        string // the reason an accepted divergence gave
	seen                              int    // index of the event that first showed it; -1 before
	repeats                           int
	steps                             []*stepNode
}

// setState applies a state and reason: a new state replaces the reason, the same state keeps it
// unless a reason is given.
func (n *stepNode) setState(state, reason string) {
	switch {
	case state != "" && state != n.state:
		n.state, n.reason = state, reason
	case reason != "":
		n.reason = reason
	}
}

func nodeNamed(list []*stepNode, name string) *stepNode {
	if i := slices.IndexFunc(list, func(n *stepNode) bool { return n.name == name }); i >= 0 {
		return list[i]
	}
	return nil
}

// applyList replaces a list by the given entries, in their order, keeping what a name already had;
// adopt finds a node that exists elsewhere under the name.
func applyList(old []*stepNode, given []adewire.StepListEntry, i int, adopt func(string) *stepNode) []*stepNode {
	out := make([]*stepNode, 0, len(given))
	for _, e := range given {
		n := nodeNamed(old, e.Name)
		if n == nil && adopt != nil {
			n = adopt(e.Name)
		}
		if n == nil {
			n = &stepNode{name: e.Name, seen: -1}
		}
		if n.seen < 0 {
			n.seen = i
		}
		n.goal, n.onFail = e.Goal, e.OnFail
		n.setState(e.State, e.Reason)
		if e.Steps != nil {
			n.steps = applyList(n.steps, *e.Steps, i, nil)
		}
		out = append(out, n)
	}
	return out
}

// timelineFold is the state deriveTimeline carries while it folds the events.
type timelineFold struct {
	v          timelineView
	rs         routeState
	top, shown []*stepNode
	extras     map[string]*stepNode
	firstEnter int
}

func (f *timelineFold) extra(name string) *stepNode {
	if n := f.extras[name]; n != nil {
		return n
	}
	n := &stepNode{name: name, seen: -1}
	f.extras[name] = n
	return n
}

// show finds a step by name, listed or not, and marks it seen; unlisted ones follow the list.
func (f *timelineFold) show(name string, i int) *stepNode {
	n := nodeNamed(f.top, name)
	if n == nil {
		n = f.extra(name)
		if !slices.Contains(f.shown, n) {
			f.shown = append(f.shown, n)
		}
	}
	if n.seen < 0 {
		n.seen = i
	}
	return n
}

// finish ends a step with outcome, listed or not, and makes it the last one touched.
func (f *timelineFold) finish(name, outcome, reason string) *stepNode {
	n := nodeNamed(f.top, name)
	if n == nil {
		n = f.extra(name)
	}
	n.setState(outcome, reason)
	if f.v.current == name {
		f.v.current, f.v.currentAt = "", 0
	}
	f.rs.last = name
	return n
}

// enter reports whether the step left the declared route.
func (f *timelineFold) enter(ev *adewire.TimelineEvent, i int) bool {
	f.v.currentAt = ev.At
	target := cmpNonEmpty(ev.Step, ev.To)
	next, declared := f.rs.declared()
	if ev.Kind == adewire.EventStepEnter {
		f.v.enters++
		if f.firstEnter < 0 {
			f.firstEnter = i
		}
	}
	f.show(target, i).repeats++
	f.rs.last, f.v.current = target, target
	return ev.OffRoute || declared && next != target
}

// stepsSet applies a steps list: the top list, or the substeps of one step.
func (f *timelineFold) stepsSet(ev *adewire.TimelineEvent, i int) {
	if ev.Step != "" {
		n := f.show(ev.Step, i)
		n.steps = applyList(n.steps, ev.Steps, i, nil)
		return
	}
	f.rs.list, f.v.hasStepsList = ev.Steps, true
	f.top = applyList(f.top, ev.Steps, i, func(name string) *stepNode { return f.extras[name] })
}

// apply folds one event into the state and marks it off-route where it left the declared route.
func (f *timelineFold) apply(ev *adewire.TimelineEvent, i int) {
	switch ev.Kind {
	case adewire.EventStepsSet:
		f.stepsSet(ev, i)
	case adewire.EventStepEnter, adewire.EventStepGoto:
		ev.OffRoute = f.enter(ev, i)
	case adewire.EventStepFinish:
		if ev.Step == "" {
			_, ev.OffRoute = f.rs.declared()
			break
		}
		f.rs.outcomes[ev.Step] = ev.Outcome
		f.finish(ev.Step, ev.Outcome, ev.Reason)
	case adewire.EventDivergence:
		// An accepted divergence closes the step as done; its reason stays on the rail.
		f.finish(ev.Step, model.AdeOutcomeDone, ev.Reason).divergence = cmpNonEmpty(ev.Reason, "accepted")
		f.rs.outcomes[ev.Step] = model.AdeOutcomeDone
	case adewire.EventWorkflowPick:
		f.v.picked = ev.Workflow
	case adewire.EventStatusSet:
		f.v.status, f.v.waitingOn, f.v.statusAt = ev.Status, ev.WaitingOn, ev.At
	}
}

// markUndone flags the events an auto-undo reverted.
func markUndone(events []adewire.TimelineEvent) {
	undone := map[string]bool{}
	for _, ev := range events {
		if ev.Kind == adewire.EventAutoUndo {
			undone[ev.UndoOf] = true
		}
	}
	for i := range events {
		events[i].Undone = undone[events[i].ID]
	}
}

// deriveTimeline folds the events into the rail, the current step and the status.
func deriveTimeline(rows []model.AdeTaskEvent) timelineView {
	f := &timelineFold{
		rs:         routeState{outcomes: map[string]string{}},
		extras:     map[string]*stepNode{},
		firstEnter: -1,
	}
	f.v.events = make([]adewire.TimelineEvent, len(rows))
	for i, row := range rows {
		ev := decodeEvent(row)
		f.apply(&ev, i)
		f.v.events[i] = ev
	}
	markUndone(f.v.events)
	f.v.settle(f.rs.list, railSteps(f.top, f.shown, f.v.current, f.firstEnter))
	return f.v
}

// settle records the latest list's names, the rail and its closed and total counts.
func (v *timelineView) settle(list []adewire.StepListEntry, rail []adewire.TimelineStep) {
	for _, e := range list {
		v.listed = append(v.listed, e.Name)
	}
	v.steps = rail
	for _, s := range rail {
		v.closed += s.Closed
		v.total += len(s.Steps)
	}
}

// railSteps is the latest list, then shown names it lacks in first-shown order.
func railSteps(top, shown []*stepNode, current string, firstEnter int) []adewire.TimelineStep {
	nodes := slices.Clone(top)
	for _, n := range shown {
		if !slices.Contains(nodes, n) {
			nodes = append(nodes, n)
		}
	}
	return railList(nodes, current, firstEnter)
}

// railList is one list's rail; current names the entered top step ("" below the top). The mark is
// current, else the latest state, else added, else pending: one rule for steps and substeps.
func railList(nodes []*stepNode, current string, firstEnter int) []adewire.TimelineStep {
	out := make([]adewire.TimelineStep, len(nodes))
	for i, n := range nodes {
		s := adewire.TimelineStep{Name: n.name, Goal: n.goal, OnFail: n.onFail, Reason: n.reason, Repeats: n.repeats, Mark: adewire.MarkPending, Divergence: n.divergence}
		switch {
		case current != "" && n.name == current:
			s.Mark = adewire.MarkCurrent
		case n.state != "" && n.state != "pending":
			s.Mark = n.state
		case firstEnter >= 0 && n.seen > firstEnter:
			s.Mark = adewire.MarkAdded
		}
		s.Steps = railList(n.steps, "", firstEnter)
		if s.Mark == adewire.MarkDone || s.Mark == adewire.MarkSkipped {
			closeUnticked(s.Steps, s.Mark)
		}
		s.Closed = closedCount(s.Steps)
		out[i] = s
	}
	return out
}

// closeUnticked gives substeps a closed parent never ticked the parent's mark; failed and partial
// ones keep theirs.
func closeUnticked(steps []adewire.TimelineStep, mark string) {
	for i := range steps {
		if m := steps[i].Mark; m == adewire.MarkPending || m == adewire.MarkAdded {
			steps[i].Mark = mark
		}
		closeUnticked(steps[i].Steps, mark)
		steps[i].Closed = closedCount(steps[i].Steps)
	}
}

// closedCount counts the done or skipped steps.
func closedCount(steps []adewire.TimelineStep) int {
	n := 0
	for _, c := range steps {
		if c.Mark == adewire.MarkDone || c.Mark == adewire.MarkSkipped {
			n++
		}
	}
	return n
}

var stepMarkText = map[string]string{
	adewire.MarkCurrent: "[>]", adewire.MarkDone: "[x]", adewire.MarkPartial: "[~]", adewire.MarkFailed: "[!]",
	adewire.MarkSkipped: "[-]", adewire.MarkAdded: "[+]", adewire.MarkPending: "[ ]",
}

// stepLine is one step's line: mark, number, name, repeat count, substep progress, declared failure
// route and reason.
func stepLine(s adewire.TimelineStep, depth, number int) string {
	line := strings.Repeat("    ", depth) + stepMarkText[s.Mark] + " " + strconv.Itoa(number) + " " + s.Name
	if s.Repeats > 1 {
		line += "  x" + strconv.Itoa(s.Repeats)
	}
	if len(s.Steps) > 0 {
		line += "  (" + strconv.Itoa(s.Closed) + "/" + strconv.Itoa(len(s.Steps)) + ")"
	}
	if s.OnFail != "" {
		line += "  (if fails: " + s.OnFail + ")"
	}
	if s.Reason != "" {
		line += "  (" + strings.Join(strings.Fields(s.Reason), " ") + ")"
	}
	return line
}

// FormatSteps is the one canonical step-list text: a line per step and substep, four spaces deeper
// per level, numbered in its own list. A last line totals the substeps when there are any.
func FormatSteps(steps []adewire.TimelineStep) string {
	if len(steps) == 0 {
		return "No steps yet."
	}
	var lines []string
	closed, total := 0, 0
	var walk func(list []adewire.TimelineStep, depth int)
	walk = func(list []adewire.TimelineStep, depth int) {
		for i, s := range list {
			lines = append(lines, stepLine(s, depth, i+1))
			closed += s.Closed
			total += len(s.Steps)
			walk(s.Steps, depth+1)
		}
	}
	walk(steps, 0)
	if total > 0 {
		lines = append(lines, "Substeps: "+strconv.Itoa(closed)+"/"+strconv.Itoa(total))
	}
	return strings.Join(lines, "\n")
}

// FormatStep is the canonical line of the step named name and its open substeps; "" when the list
// has no such step.
func FormatStep(steps []adewire.TimelineStep, name string) string {
	for i, s := range steps {
		if s.Name != name {
			continue
		}
		lines := []string{stepLine(s, 0, i+1)}
		for j, c := range s.Steps {
			if c.Mark != adewire.MarkDone && c.Mark != adewire.MarkSkipped {
				lines = append(lines, stepLine(c, 1, j+1))
			}
		}
		return strings.Join(lines, "\n")
	}
	return ""
}

func (b *TaskBoard) timelineOf(taskID string) (timelineView, error) {
	rows, err := b.deps.Tasks.Events(taskID)
	if err != nil {
		return timelineView{}, err
	}
	return deriveTimeline(rows), nil
}

// currentStepID is the rail's current step name, "" before any step.
func (b *TaskBoard) currentStepID(tc *taskCtx) string { return b.currentStepIDOf(tc.task.ID) }

func (b *TaskBoard) currentStepIDOf(taskID string) string {
	v, err := b.timelineOf(taskID)
	if err != nil {
		return ""
	}
	return v.current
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
	if _, err := b.deps.Tasks.GetTask(taskID); err != nil {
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
	pb, found := b.pickedPlaybook(v.picked)
	if found && len(pb.Bodies) > 0 {
		for i := range v.steps {
			_, onBook := pb.Phase(v.steps[i].Name)
			v.steps[i].OffPlaybook = !onBook
		}
	}
	return adewire.TaskTimeline{
		Events: events, Steps: v.steps, StepsText: FormatSteps(v.steps), Closed: v.closed, Total: v.total, Current: v.current,
		Status: v.status, WaitingOn: v.waitingOn, NeedsYou: needs[taskID], Playbook: v.picked, PlaybookFound: found,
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

// applyReminders sets each task's standing stop reminder with one grouped query.
func (b *TaskBoard) applyReminders(tasks []adewire.Task) {
	if len(tasks) == 0 {
		return
	}
	taskIDs := make([]string, len(tasks))
	for i, t := range tasks {
		taskIDs[i] = t.ID
	}
	rem, err := b.deps.Tasks.Reminders(taskIDs)
	if err != nil {
		slog.Warn("ade board: reminders", "scope", "ade", "err", err)
		return
	}
	for i := range tasks {
		if e, ok := rem[tasks[i].ID]; ok {
			ev := decodeEvent(e)
			tasks[i].Reminder = &adewire.TaskReminder{Kind: ev.Reminder, Step: ev.Step, At: ev.At}
		}
	}
}

// applyOrchestrator sets each task's orchestrator state and its count of waiting Kira requests.
func (b *TaskBoard) applyOrchestrator(tasks []adewire.Task) {
	taskIDs := make([]string, len(tasks))
	for i, t := range tasks {
		taskIDs[i] = t.ID
		tasks[i].Orchestrator = adewire.OrchestratorInfo{State: adewire.OrchestratorOff}
	}
	if len(tasks) == 0 || b.deps.Sessions == nil {
		return
	}
	waiting, err := b.deps.Tasks.UndeliveredRequests(taskIDs)
	if err != nil {
		slog.Warn("ade board: kira requests", "scope", "ade", "err", err)
		return
	}
	running, err := b.deps.Sessions.ListRunningTUI()
	if err != nil {
		slog.Warn("ade board: running sessions", "scope", "ade", "err", err)
	}
	live := map[string][]model.AdeSession{}
	for _, rec := range running {
		if orchestratorSession(rec) {
			live[rec.TaskID] = append(live[rec.TaskID], rec)
		}
	}
	tr, _ := b.tracker()
	for i := range tasks {
		id := tasks[i].ID
		info := adewire.OrchestratorInfo{State: adewire.OrchestratorOff, Waiting: waiting[id]}
		for _, rec := range live[id] {
			info.State = adewire.OrchestratorBusy
			if tr != nil && tr.Idle(rec.ID) {
				info.State = adewire.OrchestratorLive
			}
		}
		tasks[i].Orchestrator = info
	}
}
