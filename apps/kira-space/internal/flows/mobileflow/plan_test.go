package mobileflow_test

import (
	"net/http"
	"reflect"
	"slices"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/internal/flowtest"
)

const planScenario = "mobile-plan"

// planTask captures a task and gives it an estimate.
func planTask(t *testing.T, app *wireapp.App, title, est string) adewire.Task {
	t.Helper()
	tk, err := app.W.AdeTask.CaptureTask(ctx, adewire.CaptureTaskArgs{Title: title})
	if err != nil {
		t.Fatal(err)
	}
	if est == "" {
		return tk
	}
	if tk, err = app.W.AdeTask.UpdateTask(ctx, adewire.UpdateTaskArgs{TaskID: tk.ID, Patch: adewire.TaskPatch{Est: &est}}); err != nil {
		t.Fatal(err)
	}
	return tk
}

// The phone Plan is built from the desktop's board and ADE plan settings: the phone reads the same
// days, order, estimates and off days, so its timeline matches the computer's. Contract
// mobile-plan: tests/mobile/plan-order.spec.ts renders this board and expects, on the phone clock
// 2026-09-22 (a Tuesday) with 2026-09-24 off:
//
//	bands   Fri 18 (overdue), Today, Wed 23, Further out; Thu 24 and Fri 25 hold no task
//	Today   Fix cart, Ship login (2h before 2d: it merges first)
//	Wed 23  Write docs, Plan the sprint (its 2d span skips the Thu off day and ends Fri 25)
//	Fri 18  Old bug; Further out: Spike; Later: Triage; Backlog: Someday
func TestPhonePlanOrder(t *testing.T) {
	app := wireapp.New(t)
	patch := model.SettingsPatch{Ade: &model.AdePatch{OffDays: &[]string{"2026-09-24"}}}
	if _, err := app.W.Settings.Set(bridge.SettingsSetArgs{Patch: patch}); err != nil {
		t.Fatal(err)
	}
	ship := planTask(t, app, "Ship login", "2d")
	cart := planTask(t, app, "Fix cart", "2h")
	docs := planTask(t, app, "Write docs", "1h")
	sprint := planTask(t, app, "Plan the sprint", "2d")
	bug := planTask(t, app, "Old bug", "1h")
	spike := planTask(t, app, "Spike", "1h")
	triage := planTask(t, app, "Triage", "")
	someday := planTask(t, app, "Someday", "")
	if err := app.W.AdeTask.ShelveTask(ctx, adewire.ShelveTaskArgs{TaskID: someday.ID, Shelf: adewire.ShelfBacklog}); err != nil {
		t.Fatal(err)
	}
	days := map[string]string{
		ship.ID: "2026-09-22", cart.ID: "2026-09-22", docs.ID: "2026-09-23", sprint.ID: "2026-09-23",
		bug.ID: "2026-09-18", spike.ID: "2026-10-05",
	}
	set := map[string]*string{}
	for id, d := range days {
		set[id] = &d
	}
	order := []string{ship.ID, cart.ID, docs.ID, sprint.ID, bug.ID, spike.ID, triage.ID, someday.ID}
	rev := mustBoard(t, app).Plan.Rev
	if err := app.W.AdeTask.SetPlan(ctx, adewire.SetPlanArgs{Rev: rev, Order: order, Days: set}); err != nil {
		t.Fatal(err)
	}

	p, _ := newPlanPhone(t, app)
	bound := mustBoard(t, app)
	r := p.get("/api/ade/board")
	if r.Status != http.StatusOK {
		t.Fatalf("GET board = %d %s", r.Status, r.Body)
	}
	var got any
	r.json(t, &got)
	if !reflect.DeepEqual(got, normalize(t, bound)) {
		t.Errorf("phone board differs from the bound board\n got: %s", r.Body)
	}
	if !slices.Equal(bound.Plan.Order, order) || !slices.Equal(bound.Plan.Backlog, []string{someday.ID}) {
		t.Fatalf("plan order %v backlog %v, want the set order with Someday on Backlog", bound.Plan.Order, bound.Plan.Backlog)
	}
	for _, id := range []string{triage.ID, someday.ID} {
		if d, dated := bound.Plan.Day[id]; dated {
			t.Fatalf("shelved task %s has day %q", id, d)
		}
	}
	for _, tk := range bound.Tasks {
		want := map[string]string{ship.ID: "2d", cart.ID: "2h", sprint.ID: "2d"}[tk.ID]
		if want != "" && tk.Est != want {
			t.Fatalf("task %s est = %q, want %q", tk.Title, tk.Est, want)
		}
	}
	app.Contract(t, planScenario, "http:GET /api/ade/board#plan-order", r.raw(t), flowtest.Mask("createdAt"))

	cfg, err := app.W.Settings.GetAll()
	if err != nil {
		t.Fatal(err)
	}
	s := p.get("/api/ade/plan-settings")
	if s.Status != http.StatusOK {
		t.Fatalf("GET plan-settings = %d %s", s.Status, s.Body)
	}
	want := map[string]any{
		"historyDays": float64(cfg.Ade.HistoryDays), "offDays": []any{"2026-09-24"}, "workWeekendDays": []any{},
		"workdayHours": cfg.Ade.WorkdayHours, "spanDayShare": cfg.Ade.SpanDayShare,
	}
	if !reflect.DeepEqual(s.raw(t), want) {
		t.Errorf("plan settings = %s, want %v", s.Body, want)
	}
	if hasKey(s.raw(t), "headlessSettingSources") {
		t.Errorf("plan settings leak a desktop-only setting: %s", s.Body)
	}
	app.Contract(t, planScenario, "http:GET /api/ade/plan-settings", s.raw(t))
}

func mustBoard(t *testing.T, app *wireapp.App) adewire.Board {
	t.Helper()
	b, err := app.W.AdeTask.Board(ctx)
	if err != nil {
		t.Fatal(err)
	}
	return b
}

// newPlanPhone pairs one phone to a repo-less app.
func newPlanPhone(t *testing.T, app *wireapp.App) (*phone, string) {
	t.Helper()
	st := serve(t, app)
	p := newPhone(t, st.AppURL)
	return p, p.pair(app, "Ana's phone")
}
