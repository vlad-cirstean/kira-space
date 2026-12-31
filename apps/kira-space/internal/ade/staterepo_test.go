package ade

import (
	"reflect"
	"testing"
)

// Unknown is not a change: each kind of unknown keeps its own fields, and only for the same branch.
func TestHoldFacts(t *testing.T) {
	yes, no := true, false
	prev := rowFacts{branch: "feat", facts: stateRepoFacts{
		BaseState: "inferred", Merged: true, Conflicts: []string{"a"}, ConflictsMore: 2,
		Integration: []stateIntegration{{Target: "develop", Status: "merged"}},
		PR:          &statePR{Number: 7, State: "open", Mergeable: &no},
		Services:    []stateService{{Script: "db", State: "running"}},
	}}
	pr := func(number int, mergeable *bool) *statePR {
		return &statePR{Number: number, State: "open", Mergeable: mergeable}
	}
	held := prev.facts
	for _, tc := range []struct {
		name string
		next rowFacts
		want stateRepoFacts
	}{
		{"known and empty", rowFacts{branch: "feat"}, stateRepoFacts{}},
		{"check running", rowFacts{branch: "feat", conflictsUnknown: true, facts: stateRepoFacts{Merged: false, BaseState: "missing"}},
			stateRepoFacts{BaseState: "missing", Conflicts: []string{"a"}, ConflictsMore: 2}},
		{"late board keeps its fields, not services or the pr", rowFacts{branch: "feat", boardUnknown: true, facts: stateRepoFacts{PR: pr(7, &yes)}},
			stateRepoFacts{BaseState: "inferred", Merged: true, Conflicts: held.Conflicts, ConflictsMore: 2, Integration: held.Integration, PR: pr(7, &yes)}},
		{"mergeable being recomputed", rowFacts{branch: "feat", mergeableUnknown: true, facts: stateRepoFacts{PR: pr(7, nil)}},
			stateRepoFacts{PR: pr(7, &no)}},
		{"another pr", rowFacts{branch: "feat", mergeableUnknown: true, facts: stateRepoFacts{PR: pr(8, nil)}}, stateRepoFacts{PR: pr(8, nil)}},
		{"another branch", rowFacts{branch: "other", boardUnknown: true, mergeableUnknown: true, facts: stateRepoFacts{PR: pr(7, nil)}},
			stateRepoFacts{PR: pr(7, nil)}},
	} {
		if got := holdFacts(prev, tc.next).facts; !reflect.DeepEqual(got, tc.want) {
			t.Errorf("%s: facts = %+v (pr %+v), want %+v (pr %+v)", tc.name, got, got.PR, tc.want, tc.want.PR)
		}
	}
}
