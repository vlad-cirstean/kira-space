package taskfiles

import (
	"testing"
	"time"
)

func TestClassify(t *testing.T) {
	cases := map[string]Class{
		"README.md": {Kind: KindReadme}, "task.yaml": {Kind: KindTask}, "state.yaml": {Kind: KindState}, "links.yaml": {Kind: KindLinks},
		"notes/20261101T090000-a1.md": {Kind: KindNote}, "handovers/draft-implement.md": {Kind: KindDraft, Step: "implement"},
		"handovers/draft-implement.api.md": {Kind: KindDraft, Step: "implement", Target: "api"}, "handovers/draft-implement.a.b.md": {},
		"handovers/0003-review-to-implement.md": {Kind: KindHandover},
		"proofs/orders/proof.md":                {Kind: KindProof, Slug: "orders"}, "proofs/orders/totals.json": {Kind: KindProofData, Slug: "orders"},
		"proofs/orders/shot.PNG": {Kind: KindProofImage, Slug: "orders"}, "proofs/orders/shot.svg": {Kind: KindProofImage, Slug: "orders"},
		"proofs/orders/shot.gif": {}, "proofs/orders/sub/x.png": {}, "proofs/Orders/proof.md": {}, "notes/.hidden.md": {},
		".git/config": {}, "notes/deep/a.md": {}, "other.txt": {}, "handovers/1-a-to-b.md": {}, "../x": {}, "": {},
	}
	for rel, want := range cases {
		if got := Classify(rel); got != want {
			t.Errorf("Classify(%q) = %+v, want %+v", rel, got, want)
		}
	}
}

// TestDecide pins the author rule for agent writers: target author, age, op and collisions decide
// whether the user is asked.
func TestDecide(t *testing.T) {
	coll := &Collision{By: "s2", At: time.UnixMilli(5)}
	cases := []struct {
		name  string
		in    Input
		want  Outcome
		cause Cause
	}{
		{"R1 user writes anything", Input{Role: RoleUser, Kind: KindHandover, Op: OpEdit, Author: AuthorAgent}, Accept, CauseNone},
		{"R1 kira writes", Input{Role: RoleKira, Kind: KindReadme, Op: OpEdit}, Accept, CauseNone},
		{"R2 kira file written", Input{Role: RoleStep, Kind: KindState, Op: OpEdit}, Restore, CauseKiraReadOnly},
		{"R2 readme deleted", Input{Role: RoleStep, Kind: KindReadme, Op: OpDelete}, Restore, CauseKiraReadOnly},
		{"R3 draft of another step", Input{Role: RoleStep, Kind: KindDraft, Op: OpCreate, Step: "plan", CurrentStep: "implement"}, Reject, CauseWrongStage},
		{"R3 draft of a branch no run has", Input{Role: RoleStep, Kind: KindDraft, Op: OpCreate, Step: "one", CurrentStep: "one", Target: "nope", Targets: []string{"api", "web"}}, Reject, CauseWrongTarget},
		{"R3 targeted draft on a one-target step", Input{Role: RoleStep, Kind: KindDraft, Op: OpCreate, Step: "one", CurrentStep: "one", Target: "api"}, Reject, CauseWrongTarget},
		{"R4 draft of a branch of the step", Input{Role: RoleStep, Kind: KindDraft, Op: OpCreate, Step: "one", CurrentStep: "one", Target: "api", Targets: []string{"api", "web"}}, Accept, CauseNone},
		{"R4 draft of current step", Input{Role: RoleStep, Kind: KindDraft, Op: OpEdit, Step: "implement", CurrentStep: "implement", Author: AuthorAgent}, Accept, CauseNone},
		{"R5 note created", Input{Role: RoleOrchestrator, Kind: KindNote, Op: OpCreate}, Accept, CauseNone},
		{"R5 new link", Input{Role: RoleStep, Kind: KindLinks, Op: OpCreate}, Accept, CauseNone},
		{"R5 new proof", Input{Role: RoleStep, Kind: KindProof, Op: OpCreate}, Accept, CauseNone},
		{"R5 new proof side file", Input{Role: RoleStep, Kind: KindProofImage, Op: OpCreate}, Accept, CauseNone},
		{"R6 own note edited", Input{Role: RoleStep, Kind: KindNote, Op: OpEdit, Author: AuthorSelf}, Accept, CauseNone},
		{"R6 own handover deleted", Input{Role: RoleStep, Kind: KindHandover, Op: OpDelete, Author: AuthorSelf}, Accept, CauseNone},
		{"R6 own link removed", Input{Role: RoleStep, Kind: KindLinks, Op: OpDelete, Author: AuthorSelf}, Accept, CauseNone},
		{"R6 own older proof edited", Input{Role: RoleStep, Kind: KindProof, Op: OpEdit, ProofAccepted: true, Author: AuthorSelf}, Accept, CauseNone},
		{"R7 user note edited", Input{Role: RoleStep, Kind: KindNote, Op: OpEdit}, Accept, CauseNone},
		{"R7 user handover deleted", Input{Role: RoleStep, Kind: KindHandover, Op: OpDelete}, Accept, CauseNone},
		{"R7 user link edited", Input{Role: RoleStep, Kind: KindLinks, Op: OpEdit}, Accept, CauseNone},
		{"R8 slot replaced", Input{Role: RoleStep, Kind: KindLinks, Op: OpEdit, Slot: true}, Accept, CauseNone},
		{"R8 slot cleared", Input{Role: RoleStep, Kind: KindLinks, Op: OpDelete, Slot: true, Author: AuthorAgent}, Accept, CauseNone},
		{"R9 latest other note edited", Input{Role: RoleStep, Kind: KindNote, Op: OpEdit, Author: AuthorAgent, Latest: true}, Accept, CauseNone},
		{"R9 latest other handover edited", Input{Role: RoleStep, Kind: KindHandover, Op: OpEdit, Author: AuthorAgent, Latest: true}, Accept, CauseNone},
		{"R9 latest other proof edited", Input{Role: RoleStep, Kind: KindProof, Op: OpEdit, ProofAccepted: true, Author: AuthorAgent, Latest: true}, Accept, CauseNone},
		{"R9 latest other proof file created", Input{Role: RoleStep, Kind: KindProofData, Op: OpCreate, ProofAccepted: true, Author: AuthorAgent, Latest: true}, Accept, CauseNone},
		{"R10 older other note edited", Input{Role: RoleStep, Kind: KindNote, Op: OpEdit, Author: AuthorAgent}, Pending, CauseNote},
		{"R10 older other handover edited", Input{Role: RoleStep, Kind: KindHandover, Op: OpEdit, Author: AuthorAgent}, Pending, CauseHandover},
		{"R11 older other proof edited", Input{Role: RoleStep, Kind: KindProof, Op: OpEdit, ProofAccepted: true, Author: AuthorAgent}, Pending, CauseProof},
		{"R11 older other proof image edited", Input{Role: RoleStep, Kind: KindProofImage, Op: OpEdit, ProofAccepted: true, Author: AuthorAgent}, Pending, CauseProof},
		{"R12 other link edited", Input{Role: RoleStep, Kind: KindLinks, Op: OpEdit, Author: AuthorAgent}, Pending, CauseLink},
		{"R12 other link removed", Input{Role: RoleStep, Kind: KindLinks, Op: OpDelete, Author: AuthorAgent}, Pending, CauseLink},
		{"R13 latest other note deleted", Input{Role: RoleStep, Kind: KindNote, Op: OpDelete, Author: AuthorAgent, Latest: true}, Pending, CauseNote},
		{"R13 latest other handover deleted", Input{Role: RoleStep, Kind: KindHandover, Op: OpDelete, Author: AuthorAgent, Latest: true}, Pending, CauseHandover},
		{"R14 other proof deleted", Input{Role: RoleStep, Kind: KindProof, Op: OpDelete, ProofAccepted: true, Author: AuthorAgent}, Pending, CauseProofDelete},
		{"R14 latest other proof deleted", Input{Role: RoleStep, Kind: KindProof, Op: OpDelete, ProofAccepted: true, Author: AuthorAgent, Latest: true}, Pending, CauseProofDelete},
		{"R15 collision on a free change", Input{Role: RoleStep, Kind: KindDraft, Op: OpEdit, Step: "a", CurrentStep: "a", Collision: coll}, Pending, CauseCollision},
		{"R15 collision on a latest note edit", Input{Role: RoleStep, Kind: KindNote, Op: OpEdit, Author: AuthorAgent, Latest: true, Collision: coll}, Pending, CauseCollision},
		{"R15 collision cause stays the author cause", Input{Role: RoleStep, Kind: KindNote, Op: OpEdit, Author: AuthorAgent, Collision: coll}, Pending, CauseNote},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			d := Decide("f", tc.in)
			if d.Outcome != tc.want || d.Cause != tc.cause {
				t.Fatalf("got %+v, want outcome %s cause %q", d, tc.want, tc.cause)
			}
		})
	}
}
