package ade

import (
	"reflect"
	"slices"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
)

// tl builds events in order; every event is the orchestrator's unless stated.
type tl struct{ rows []model.AdeTaskEvent }

func (t *tl) add(kind, role string, d eventData) *tl {
	ev, err := newEvent("t1", kind, eventActor{role: role}, d, int64(len(t.rows)+1))
	if err != nil {
		panic(err)
	}
	t.rows = append(t.rows, ev)
	return t
}

func (t *tl) set(names ...string) *tl {
	var list []adewire.StepListEntry
	for _, n := range names {
		name, onFail, _ := strings.Cut(n, ">")
		list = append(list, adewire.StepListEntry{Name: name, OnFail: onFail})
	}
	return t.add(adewire.EventStepsSet, model.AdeActorOrchestrator, eventData{Steps: list})
}

func (t *tl) enter(name string) *tl {
	return t.add(adewire.EventStepEnter, model.AdeActorOrchestrator, eventData{Step: name})
}

func (t *tl) goTo(from, to, reason string) *tl {
	return t.add(adewire.EventStepGoto, model.AdeActorOrchestrator, eventData{From: from, To: to, Reason: reason})
}

func (t *tl) finish(name, outcome string) *tl {
	return t.add(adewire.EventStepFinish, model.AdeActorOrchestrator, eventData{Step: name, Outcome: outcome})
}

func marks(v timelineView) []string {
	out := make([]string, len(v.steps))
	for i, s := range v.steps {
		out[i] = s.Name + ":" + s.Mark
	}
	return out
}

func offRoutes(v timelineView) []bool {
	var out []bool
	for _, e := range v.events {
		out = append(out, e.OffRoute)
	}
	return out
}

func TestDeriveTimeline(t *testing.T) {
	cases := []struct {
		name  string
		build func() *tl
		marks []string
		cur   string
		off   []bool
	}{
		{
			name:  "list without events is all pending",
			build: func() *tl { return (&tl{}).set("plan", "build") },
			marks: []string{"plan:pending", "build:pending"},
		},
		{
			name: "latest outcome wins and a finish clears current",
			build: func() *tl {
				return (&tl{}).set("plan", "build").enter("plan").finish("plan", "failed").enter("plan").finish("plan", "done")
			},
			marks: []string{"plan:done", "build:pending"},
			off:   []bool{false, false, false, false, false},
		},
		{
			name:  "finishing another step keeps current",
			build: func() *tl { return (&tl{}).set("plan", "build").enter("plan").finish("build", "skipped") },
			marks: []string{"plan:current", "build:skipped"},
			cur:   "plan",
			off:   []bool{false, false, false},
		},
		{
			name:  "unknown entered name is appended after the list",
			build: func() *tl { return (&tl{}).set("plan").enter("plan").enter("hotfix") },
			marks: []string{"plan:pending", "hotfix:current"},
			cur:   "hotfix",
		},
		{
			name: "reorder keeps marks by name, a rename starts unmarked and added",
			build: func() *tl {
				return (&tl{}).set("plan", "build").enter("plan").finish("plan", "done").set("build", "plan", "ship")
			},
			marks: []string{"build:pending", "plan:done", "ship:added"},
		},
		{
			name: "re-entry counts repeats through enter and goto",
			build: func() *tl {
				return (&tl{}).set("plan", "build>plan").enter("plan").enter("build").finish("build", "failed").goTo("build", "plan", "redo").enter("build")
			},
			marks: []string{"plan:pending", "build:current"},
			cur:   "build",
		},
		{
			name: "failed step with onFail routes there, done steps route to the next entry",
			build: func() *tl {
				return (&tl{}).set("plan", "build>plan", "review").enter("plan").finish("plan", "done").enter("build").finish("build", "failed").goTo("build", "plan", "redo")
			},
			marks: []string{"plan:current", "build:failed", "review:pending"},
			cur:   "plan",
			off:   []bool{false, false, false, false, false, false},
		},
		{
			name: "enter off the declared route is flagged, with no onFail a failed step has no route",
			build: func() *tl {
				return (&tl{}).set("plan", "build", "review").enter("plan").enter("review").finish("review", "failed").enter("plan")
			},
			marks: []string{"plan:current", "build:pending", "review:failed"},
			cur:   "plan",
			off:   []bool{false, false, true, false, false},
		},
		{
			name: "goto off the route is flagged",
			build: func() *tl {
				return (&tl{}).set("plan", "build>plan", "review").enter("plan").finish("plan", "done").enter("build").finish("build", "failed").goTo("build", "review", "skip ahead")
			},
			marks: []string{"plan:done", "build:failed", "review:current"},
			cur:   "review",
			off:   []bool{false, false, false, false, false, true},
		},
		{
			name: "task end while a step is still pending is flagged, at the last step it is not",
			build: func() *tl {
				return (&tl{}).set("plan", "build").enter("plan").finish("plan", "done").finish("", "done")
			},
			marks: []string{"plan:done", "build:pending"},
			off:   []bool{false, false, false, true},
		},
		{
			name: "task end after the last step is not flagged",
			build: func() *tl {
				return (&tl{}).set("plan", "build").enter("build").finish("build", "done").finish("", "done")
			},
			marks: []string{"plan:pending", "build:done"},
			off:   []bool{false, false, false, false},
		},
	}
	for _, c := range cases {
		t.Run(c.name, func(t *testing.T) {
			v := deriveTimeline(c.build().rows)
			if got := marks(v); !reflect.DeepEqual(got, c.marks) {
				t.Errorf("marks = %v, want %v", got, c.marks)
			}
			if v.current != c.cur {
				t.Errorf("current = %q, want %q", v.current, c.cur)
			}
			if c.off != nil {
				if got := offRoutes(v); !reflect.DeepEqual(got, c.off) {
					t.Errorf("offRoute = %v, want %v", got, c.off)
				}
			}
		})
	}
}

func TestDeriveTimelineRepeatsAndAdded(t *testing.T) {
	v := deriveTimeline((&tl{}).set("plan", "build>plan").enter("plan").enter("build").finish("build", "failed").goTo("build", "plan", "redo").enter("build").set("plan", "build", "docs").rows)
	want := map[string]int{"plan": 2, "build": 2, "docs": 0}
	for _, s := range v.steps {
		if s.Repeats != want[s.Name] {
			t.Errorf("%s repeats = %d, want %d", s.Name, s.Repeats, want[s.Name])
		}
	}
	if last := v.steps[len(v.steps)-1]; last.Name != "docs" || last.Mark != adewire.MarkAdded {
		t.Errorf("docs = %+v, want added", last)
	}
}

func TestDeriveTimelineStatus(t *testing.T) {
	v := deriveTimeline((&tl{}).enter("plan").rows)
	if v.status != "" || v.waitingOn != "" {
		t.Errorf("no status.set: %+v", v)
	}
	b := (&tl{}).enter("plan")
	b.add(adewire.EventStatusSet, model.AdeActorOrchestrator, eventData{Status: "reviewing", WaitingOn: "a reply"})
	if v := deriveTimeline(b.rows); v.status != "reviewing" || v.waitingOn != "a reply" {
		t.Errorf("newest status.set: %+v", v)
	}
	b.add(adewire.EventStatusSet, model.AdeActorUser, eventData{Status: "done"})
	if v := deriveTimeline(b.rows); v.status != "done" || v.waitingOn != "" {
		t.Errorf("a later event without waitingOn must clear it: %+v", v)
	}
}

func TestFormatSteps(t *testing.T) {
	steps := []adewire.TimelineStep{
		{Name: "Plan", Mark: adewire.MarkDone, Repeats: 1},
		{Name: "Build", Mark: adewire.MarkFailed, Repeats: 1, OnFail: "Plan"},
		{Name: "Test", Mark: adewire.MarkCurrent, Repeats: 2, OnFail: "Build"},
		{Name: "Docs", Mark: adewire.MarkAdded},
		{Name: "Review", Mark: adewire.MarkPending},
		{Name: "Ship", Mark: adewire.MarkSkipped, Repeats: 1},
	}
	want := strings.Join([]string{
		"[x] 1 Plan",
		"[!] 2 Build  (if fails: Plan)",
		"[>] 3 Test  x2  (if fails: Build)",
		"[+] 4 Docs",
		"[ ] 5 Review",
		"[-] 6 Ship",
	}, "\n")
	if got := FormatSteps(steps); got != want {
		t.Errorf("FormatSteps:\n%s\nwant:\n%s", got, want)
	}
	if got := FormatSteps(nil); got != "No steps yet." {
		t.Errorf("empty = %q", got)
	}
}

// sub is a substep entry: "name", "name:state" or "name:state:reason".
func sub(spec string) adewire.StepListEntry {
	p := strings.SplitN(spec, ":", 3)
	e := adewire.StepListEntry{Name: p[0]}
	if len(p) > 1 {
		e.State = p[1]
	}
	if len(p) > 2 {
		e.Reason = p[2]
	}
	return e
}

func subs(specs ...string) *[]adewire.StepListEntry {
	out := make([]adewire.StepListEntry, len(specs))
	for i, s := range specs {
		out[i] = sub(s)
	}
	return &out
}

// withSubs is the orchestrator's list call: each top name takes the substeps given for it.
func (t *tl) withSubs(top []string, by map[string]*[]adewire.StepListEntry) *tl {
	var list []adewire.StepListEntry
	for _, n := range top {
		list = append(list, adewire.StepListEntry{Name: n, Steps: by[n]})
	}
	return t.add(adewire.EventStepsSet, model.AdeActorOrchestrator, eventData{Steps: list})
}

// stepSubs is a step agent's call: the substeps of its own step.
func (t *tl) stepSubs(step string, list *[]adewire.StepListEntry) *tl {
	return t.add(adewire.EventStepsSet, model.AdeActorStep, eventData{Step: step, Steps: *list})
}

func subMarks(s adewire.TimelineStep) []string {
	out := make([]string, len(s.Steps))
	for i, c := range s.Steps {
		out[i] = c.Name + ":" + c.Mark
	}
	return out
}

func TestDeriveSubsteps(t *testing.T) {
	cases := []struct {
		name  string
		build func() *tl
		want  []string
		prog  [2]int // closed, total on the whole task
	}{
		{
			name: "states set marks; an omitted state keeps the derived one",
			build: func() *tl {
				return (&tl{}).withSubs([]string{"Build"}, map[string]*[]adewire.StepListEntry{"Build": subs("unit", "e2e")}).
					enter("Build").stepSubs("Build", subs("unit:done", "e2e:partial", "lint:skipped:no linter")).
					stepSubs("Build", subs("unit", "e2e", "lint"))
			},
			want: []string{"unit:done", "e2e:partial", "lint:skipped"},
			prog: [2]int{2, 3},
		},
		{
			name: "a state change without a reason clears it; the same state keeps it",
			build: func() *tl {
				return (&tl{}).withSubs([]string{"Build"}, map[string]*[]adewire.StepListEntry{"Build": subs("lint:skipped:no linter")}).
					enter("Build").stepSubs("Build", subs("lint:skipped")).stepSubs("Build", subs("lint:done"))
			},
			want: []string{"lint:done"},
			prog: [2]int{1, 1},
		},
		{
			name: "orchestrator list without steps keeps the substeps; an empty one replaces them",
			build: func() *tl {
				return (&tl{}).withSubs([]string{"Build"}, map[string]*[]adewire.StepListEntry{"Build": subs("unit:done")}).
					withSubs([]string{"Build"}, nil)
			},
			want: []string{"unit:done"},
			prog: [2]int{1, 1},
		},
		{
			name: "an empty list replaces them",
			build: func() *tl {
				return (&tl{}).withSubs([]string{"Build"}, map[string]*[]adewire.StepListEntry{"Build": subs("unit:done")}).
					withSubs([]string{"Build"}, map[string]*[]adewire.StepListEntry{"Build": subs()})
			},
			want: []string{},
		},
		{
			name: "a substep added after the first enter shows added; reorder keeps states",
			build: func() *tl {
				return (&tl{}).withSubs([]string{"Build"}, map[string]*[]adewire.StepListEntry{"Build": subs("unit:done")}).
					enter("Build").stepSubs("Build", subs("docs", "unit"))
			},
			want: []string{"docs:added", "unit:done"},
			prog: [2]int{1, 2},
		},
		{
			name: "a scoped call on a name outside the list appends that step",
			build: func() *tl {
				return (&tl{}).set("Plan").stepSubs("Hotfix", subs("patch:done"))
			},
			want: nil,
			prog: [2]int{1, 1},
		},
		{
			name: "finish after a list state wins, and the reverse",
			build: func() *tl {
				return (&tl{}).set("Build").add(adewire.EventStepFinish, model.AdeActorStep, eventData{Step: "Build", Outcome: "done"}).
					withSubs([]string{"Build"}, nil).
					add(adewire.EventStepsSet, model.AdeActorOrchestrator, eventData{Steps: []adewire.StepListEntry{{Name: "Build", State: "partial"}}})
			},
			want: []string{},
		},
	}
	for _, c := range cases {
		t.Run(c.name, func(t *testing.T) {
			v := deriveTimeline(c.build().rows)
			if c.want != nil {
				if got := subMarks(v.steps[0]); !reflect.DeepEqual(got, c.want) {
					t.Errorf("substeps = %v, want %v", got, c.want)
				}
			}
			if got := [2]int{v.closed, v.total}; got != c.prog {
				t.Errorf("closed/total = %v, want %v", got, c.prog)
			}
		})
	}
	t.Run("the latest state-bearing event wins on a step", func(t *testing.T) {
		v := deriveTimeline((&tl{}).set("Build").finish("Build", "done").
			add(adewire.EventStepsSet, model.AdeActorOrchestrator, eventData{Steps: []adewire.StepListEntry{{Name: "Build", State: "partial", Reason: "tests left"}}}).rows)
		if s := v.steps[0]; s.Mark != adewire.MarkPartial || s.Reason != "tests left" {
			t.Errorf("Build = %+v, want partial with its reason", s)
		}
		v = deriveTimeline((&tl{}).add(adewire.EventStepsSet, model.AdeActorOrchestrator, eventData{Steps: []adewire.StepListEntry{{Name: "Build", State: "partial"}}}).finish("Build", "done").rows)
		if s := v.steps[0]; s.Mark != adewire.MarkDone || s.Reason != "" {
			t.Errorf("Build = %+v, want done", s)
		}
	})
	t.Run("substeps never touch the route", func(t *testing.T) {
		v := deriveTimeline((&tl{}).withSubs([]string{"Plan", "Build"}, map[string]*[]adewire.StepListEntry{"Plan": subs("a", "b")}).
			enter("Plan").finish("Plan", "done").enter("Build").rows)
		if got := offRoutes(v); !reflect.DeepEqual(got, []bool{false, false, false, false}) {
			t.Errorf("offRoute = %v, want none", got)
		}
	})
}

func TestFormatSubsteps(t *testing.T) {
	v := deriveTimeline((&tl{}).withSubs([]string{"Plan", "Build", "Review"}, map[string]*[]adewire.StepListEntry{
		"Build": subs("unit tests:done", "e2e:partial", "lint:skipped:no linter in\nthis repo", "docs:done"),
	}).enter("Plan").finish("Plan", "done").enter("Build").enter("Build").rows)
	want := strings.Join([]string{
		"[x] 1 Plan",
		"[>] 2 Build  x2  (3/4)",
		"    [x] 1 unit tests",
		"    [~] 2 e2e",
		"    [-] 3 lint  (no linter in this repo)",
		"    [x] 4 docs",
		"[ ] 3 Review",
		"Substeps: 3/4",
	}, "\n")
	if got := FormatSteps(v.steps); got != want {
		t.Errorf("FormatSteps:\n%s\nwant:\n%s", got, want)
	}
}

func TestFormatSubstepsClosedParent(t *testing.T) {
	v := deriveTimeline((&tl{}).withSubs([]string{"Build"}, map[string]*[]adewire.StepListEntry{
		"Build": subs("unit tests:done", "e2e:partial", "lint", "docs:failed"),
	}).enter("Build").finish("Build", "done").rows)
	want := strings.Join([]string{
		"[x] 1 Build  (2/4)",
		"    [x] 1 unit tests",
		"    [~] 2 e2e",
		"    [x] 3 lint",
		"    [!] 4 docs",
		"Substeps: 2/4",
	}, "\n")
	if got := FormatSteps(v.steps); got != want {
		t.Errorf("FormatSteps:\n%s\nwant:\n%s", got, want)
	}
}

// stateChildren derives a child's current step from only the kinds that move it.
func TestCurrentStepFromKindSubset(t *testing.T) {
	builds := []*tl{
		(&tl{}).set("plan", "build", "ship").enter("plan").finish("plan", "done").enter("build"),
		(&tl{}).set("plan", "build").enter("plan").goTo("plan", "build", "skip ahead").enter("plan").finish("plan", "failed"),
		(&tl{}).withSubs([]string{"plan", "build"}, map[string]*[]adewire.StepListEntry{"build": subs("a", "b")}).enter("build").
			add(adewire.EventDivergence, model.AdeActorOrchestrator, eventData{Step: "build", Reason: "ok"}).enter("plan"),
		(&tl{}).enter("extra").set("plan").finish("extra", "done"),
	}
	for i, b := range builds {
		var subset []model.AdeTaskEvent
		for _, r := range b.rows {
			if slices.Contains(currentStepKinds, r.Kind) {
				subset = append(subset, r)
			}
		}
		if got, want := deriveTimeline(subset).current, deriveTimeline(b.rows).current; got != want {
			t.Errorf("case %d: subset current %q, full %q", i, got, want)
		}
	}
}

func TestKeepsEntries(t *testing.T) {
	steps := []agentmcp.StepEntry{{Name: "Plan"}, {Name: "Review", State: "skipped", Reason: "not needed"}}
	if err := keepsEntries("steps list", []string{"Plan", "Review"}, steps); err != nil {
		t.Errorf("a list naming every entry = %v, want nil", err)
	}
	err := keepsEntries("steps list", []string{"Plan", "Build", "Review", "Ship"}, steps)
	if err == nil || !strings.Contains(err.Error(), "Build, Ship") || !strings.Contains(err.Error(), "skipped and a reason") {
		t.Errorf("a list missing entries = %v, want the missing names and the fix", err)
	}
}
