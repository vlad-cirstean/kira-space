package crsnap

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
		{"failed again on a new head", with(open, func(s *CRSnap) { s.ChecksState, s.Head = "FAILURE", "a1" }), with(open, func(s *CRSnap) { s.ChecksState, s.Head = "FAILURE", "a2" }), []string{"checksFailed"}},
		{"stored without a head", with(open, func(s *CRSnap) { s.ChecksState = "FAILURE" }), with(open, func(s *CRSnap) { s.ChecksState, s.Head = "FAILURE", "a2" }), nil},
		{"checks passed", open.Encode(), with(open, func(s *CRSnap) { s.ChecksState = "SUCCESS" }), []string{"checksPassed"}},
		{"merged with passing checks", open.Encode(), with(open, func(s *CRSnap) { s.State, s.ChecksState = "merged", "SUCCESS" }), []string{"merged", "checksPassed"}},
		{"closed", open.Encode(), with(open, func(s *CRSnap) { s.State = "closed" }), []string{"closed"}},
		{"already closed", with(open, func(s *CRSnap) { s.State = "closed" }), with(open, func(s *CRSnap) { s.State = "closed" }), nil},
		{"changes requested", with(open, func(s *CRSnap) { s.ReviewDecision = "REVIEW_REQUIRED" }), with(open, func(s *CRSnap) { s.ReviewDecision = "CHANGES_REQUESTED" }), []string{"changesRequested"}},
		{"approved", open.Encode(), with(open, func(s *CRSnap) { s.ReviewDecision = "APPROVED" }), []string{"approved"}},
		{"review unchanged", with(open, func(s *CRSnap) { s.ReviewDecision = "APPROVED" }), with(open, func(s *CRSnap) { s.ReviewDecision = "APPROVED" }), nil},
		{"approval withdrawn", with(open, func(s *CRSnap) { s.ReviewDecision = "APPROVED" }), open.Encode(), nil},
		{"closed with failed checks", open.Encode(), with(open, func(s *CRSnap) { s.State, s.ChecksState = "closed", "FAILURE" }), []string{"closed", "checksFailed"}},
		{"v1 skips review", `{"v":1,"present":true,"state":"open"}`, with(open, func(s *CRSnap) { s.State, s.ReviewDecision = "merged", "APPROVED" }), []string{"merged"}},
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

func TestConflictStarted(t *testing.T) {
	clean, conflict := ConflictSnap{}.Encode(), ConflictSnap{Conflict: true}.Encode()
	for _, tc := range []struct {
		name, prev, cur string
		want            bool
	}{
		{"starts", clean, conflict, true},
		{"stands", conflict, conflict, false},
		{"ends", conflict, clean, false},
		{"unreadable", "not json", conflict, false},
	} {
		if got := ConflictStarted(tc.prev, tc.cur); got != tc.want {
			t.Errorf("%s = %v, want %v", tc.name, got, tc.want)
		}
	}
}
