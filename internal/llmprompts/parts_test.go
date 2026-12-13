package llmprompts

import (
	"reflect"
	"testing"
)

func TestRenderPartsWrapsValues(t *testing.T) {
	v := StepSentBackVars{Step: "Verify", Reason: "red"}
	got, err := RenderParts(Defaults(), "ade.step.sentBack", v)
	if err != nil {
		t.Fatal(err)
	}
	want := []Part{
		{Text: "Step "}, {Var: "Step", Value: "Verify"}, {Text: " is back with you: "}, {Var: "Reason", Value: "red"},
		{Text: ". Fix it, then call state step.finish again."},
	}
	if !reflect.DeepEqual(got, want) {
		t.Fatalf("parts = %+v", got)
	}
}

func TestRenderPartsEmptyAndMarkers(t *testing.T) {
	v := StepSentBackVars{Step: "", Reason: "a﷐b﷒"}
	got, err := RenderParts(Defaults(), "ade.step.sentBack", v)
	if err != nil {
		t.Fatal(err)
	}
	for _, p := range got {
		if p.Var == "Step" {
			t.Fatalf("empty value chipped: %+v", got)
		}
		if p.Var == "Reason" && p.Value != "ab" {
			t.Fatalf("markers kept: %q", p.Value)
		}
	}
}

func TestRenderPartsNestedNames(t *testing.T) {
	v := RebaseVars{Onto: "origin/main", Stack: []RebaseStackVar{{Name: "a", Worktree: "/w/a", ParentRef: "origin/main"}}}
	got, err := RenderParts(Defaults(), "ade.rebase.prompt", v)
	if err != nil {
		t.Fatal(err)
	}
	found := false
	for _, p := range got {
		if p.Var == "Stack.Worktree" && p.Value == "/w/a" {
			found = true
		}
	}
	if !found {
		t.Fatalf("no Stack.Worktree chip: %+v", got)
	}
}

func TestRenderPartsSelfCheckFallsBack(t *testing.T) {
	e := mustEntry("ade.step.sentBack")
	text := func(ID) string { return `{{if eq .Step "Verify"}}same{{else}}other{{end}}` }
	got, err := renderPartsWith(e, text, StepSentBackVars{Step: "Verify"})
	if err != nil {
		t.Fatal(err)
	}
	if want := []Part{{Text: "same"}}; !reflect.DeepEqual(got, want) {
		t.Fatalf("parts = %+v", got)
	}
}
