package taskfiles

import (
	"fmt"
	"slices"
	"strings"
	"time"
)

// Role is who writes: agent roles go through the decision matrix; the user and Kira are accepted.
type Role string

// Writer roles: headless run, step session, review agent, orchestrator, the user and Kira.
const (
	RoleRun    Role = "run"
	RoleManual Role = "manual"
	RoleReview Role = "review"
	RoleOrch   Role = "orch"
	RoleUser   Role = "user"
	RoleKira   Role = "kira"
)

func (r Role) Agent() bool {
	return r == RoleRun || r == RoleManual || r == RoleReview || r == RoleOrch
}

type Op string

const (
	OpCreate Op = "create"
	OpEdit   Op = "edit"
	OpDelete Op = "delete"
)

type Outcome string

const (
	// Accept applies the change to the cache at once.
	Accept Outcome = "accept"
	// Pending holds the change for the user's approval.
	Pending Outcome = "pending"
	// Reject drops the change and removes the file.
	Reject Outcome = "reject"
	// Restore rewrites the file from the accepted copy.
	Restore Outcome = "restore"
)

// Cause is why a change needs approval; it picks the label and the reply phrase.
type Cause string

const (
	CauseNone         Cause = ""
	CauseLink         Cause = "link"
	CauseNote         Cause = "note"
	CauseHandover     Cause = "handover"
	CauseProof        Cause = "proof"
	CauseProofDelete  Cause = "proofdelete"
	CauseCollision    Cause = "collision"
	CauseWrongStage   Cause = "stage"
	CauseWrongTarget  Cause = "target"
	CauseKiraReadOnly Cause = "readonly"
)

// Collision says another writer changed the file after the calling session's last sync.
type Collision struct {
	By string
	At time.Time
}

type Author string

// AuthorNone covers a target nobody wrote yet, the user's, Kira's and an orchestrator pass's.
const (
	AuthorNone  Author = ""
	AuthorSelf  Author = "self"
	AuthorAgent Author = "agent"
)

// AuthorOf classifies a target; an agent target with another or no session id is another agent's.
func AuthorOf(agent bool, session, caller string) Author {
	switch {
	case !agent:
		return AuthorNone
	case session != "" && session == caller:
		return AuthorSelf
	}
	return AuthorAgent
}

type Input struct {
	Role Role
	Kind Kind
	Op   Op
	// Author is who wrote the target. Only another agent's content asks the user.
	Author Author
	// Slot marks a Jira or PR slot change: no author, never asks.
	Slot bool
	// Step is a draft file's step id; CurrentStep is the task's current one.
	Step, CurrentStep string
	// Target is a draft file's branch slug; Targets are the valid slugs of the current step, nil
	// when it has fewer than two.
	Target  string
	Targets []string
	// ProofAccepted is true when the proof folder already has an accepted proof.md.
	ProofAccepted bool
	// Latest is the newest note, handover or proof: an agent edit of it needs no approval.
	Latest    bool
	Collision *Collision
}

type Decision struct {
	Outcome Outcome
	Cause   Cause
	Message string
	// Collision is set when another writer changed the file since the session's last sync.
	Collision *Collision
}

func Decide(rel string, in Input) Decision {
	switch {
	case !in.Role.Agent():
		return Decision{Outcome: Accept}
	case in.Kind.KiraOwned():
		return Decision{Outcome: Restore, Cause: CauseKiraReadOnly, Message: rel + ": read-only, Kira restored it."}
	case in.Kind == KindDraft && in.CurrentStep != "" && in.Step != in.CurrentStep:
		return Decision{Outcome: Reject, Cause: CauseWrongStage,
			Message: fmt.Sprintf("%s: the task moved on to %s. Write %s instead.", rel, in.CurrentStep, draftPaths(in.CurrentStep, in.Targets, in.Target))}
	case in.Kind == KindDraft && in.Target != "" && !slices.Contains(in.Targets, in.Target):
		return Decision{Outcome: Reject, Cause: CauseWrongTarget,
			Message: fmt.Sprintf("%s: no branch %s runs this step. Write %s.", rel, in.Target, draftPaths(in.Step, in.Targets, ""))}
	}
	cause := approvalCause(in)
	if cause == CauseNone && in.Collision != nil {
		cause = CauseCollision
	}
	if cause == CauseNone {
		return Decision{Outcome: Accept}
	}
	return Decision{Outcome: Pending, Cause: cause, Collision: in.Collision}
}

// draftPaths names the draft files a step accepts: its plain path, or one per target. The caller's
// own target alone when the step has it.
func draftPaths(step string, targets []string, own string) string {
	if len(targets) == 0 {
		return fmt.Sprintf("handovers/draft-%s.md", step)
	}
	if own != "" && slices.Contains(targets, own) {
		return fmt.Sprintf("handovers/draft-%s.%s.md", step, own)
	}
	paths := make([]string, len(targets))
	for i, t := range targets {
		paths[i] = fmt.Sprintf("handovers/draft-%s.%s.md", step, t)
	}
	return strings.Join(paths, " or ")
}

// approvalCause puts an agent change behind the user; only another agent's content asks.
func approvalCause(in Input) Cause {
	other := in.Author == AuthorAgent
	switch in.Kind {
	case KindNote:
		if other && (in.Op == OpDelete || (in.Op == OpEdit && !in.Latest)) {
			return CauseNote
		}
	case KindHandover:
		if other && (in.Op == OpDelete || (in.Op == OpEdit && !in.Latest)) {
			return CauseHandover
		}
	case KindLinks:
		if other && !in.Slot && in.Op != OpCreate {
			return CauseLink
		}
	case KindProof, KindProofData, KindProofImage:
		switch {
		case !in.ProofAccepted:
		case !other:
		case in.Op == OpDelete && in.Kind == KindProof:
			return CauseProofDelete
		case in.Op == OpDelete || !in.Latest:
			return CauseProof
		}
	}
	return CauseNone
}

var causeText = map[Cause]string{
	CauseLink:        "another agent's link",
	CauseNote:        "another agent's note",
	CauseHandover:    "another agent's handover",
	CauseProof:       "another agent's proof",
	CauseProofDelete: "deleting another agent's proof",
}
