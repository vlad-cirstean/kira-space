package updates

import (
	"slices"
	"testing"
)

func TestTransitions(t *testing.T) {
	open := CRSnap{Present: true, State: "open"}
	with := func(s CRSnap, f func(*CRSnap)) string { f(&s); return s.Encode() }
	cases := []struct {
		name      string
		prev, cur string
		want      []string
	}{
		{"unchanged", open.Encode(), open.Encode(), nil},
		{"opened", CRSnap{}.Encode(), open.Encode(), []string{"opened"}},
		{"replaced", with(open, func(s *CRSnap) { s.Number = 1; s.State = "closed" }), with(open, func(s *CRSnap) { s.Number = 2 }), []string{"opened"}},
		{"vanished", open.Encode(), CRSnap{}.Encode(), nil},
		{"open to merged", open.Encode(), with(open, func(s *CRSnap) { s.State = "merged" }), []string{"merged"}},
		{"checks failed", with(open, func(s *CRSnap) { s.ChecksState = "PENDING" }), with(open, func(s *CRSnap) { s.ChecksState = "FAILURE" }), []string{"checksFailed"}},
		{"failure to error", with(open, func(s *CRSnap) { s.ChecksState = "FAILURE" }), with(open, func(s *CRSnap) { s.ChecksState = "ERROR" }), nil},
		{"checks passed", open.Encode(), with(open, func(s *CRSnap) { s.ChecksState = "SUCCESS" }), []string{"checksPassed"}},
		{"merged with passing checks", open.Encode(), with(open, func(s *CRSnap) { s.State, s.ChecksState = "merged", "SUCCESS" }), []string{"merged", "checksPassed"}},
		{"version mismatch", `{"v":0,"present":true}`, open.Encode(), nil},
		{"unreadable", `not json`, open.Encode(), nil},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			if got := Transitions(tc.prev, tc.cur); !slices.Equal(got, tc.want) {
				t.Fatalf("transitions = %v, want %v", got, tc.want)
			}
		})
	}
}
