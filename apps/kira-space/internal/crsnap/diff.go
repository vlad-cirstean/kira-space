// Package crsnap snapshots a task branch's change request and names the transitions between two
// snapshots that the timeline records.
package crsnap

func isFailed(checks string) bool { return checks == "FAILURE" || checks == "ERROR" }

// Transitions names what moved between two stored change request snapshots, in a fixed order:
// opened, merged, closed, checksFailed, checksPassed, changesRequested, approved. It is nil when
// either snapshot is unreadable or of an unknown version. A failure on a new head counts as failed
// again, as no pass may see it pending in between. A v1 prev has no review decision, so the
// review transitions are skipped for it.
func Transitions(prev, cur string) []string {
	var a, b CRSnap
	if !DecodeCR(prev, &a) || !DecodeCR(cur, &b) {
		return nil
	}
	if !a.Present && b.Present {
		return []string{"opened"}
	}
	if !a.Present || !b.Present {
		return nil
	}
	if a.Number != 0 && b.Number != 0 && a.Number != b.Number {
		// A new change request took the branch's place.
		return []string{"opened"}
	}
	var out []string
	if a.State != "merged" && b.State == "merged" {
		out = append(out, "merged")
	}
	if a.State != "closed" && b.State == "closed" {
		out = append(out, "closed")
	}
	newHead := a.Head != "" && b.Head != "" && a.Head != b.Head
	if isFailed(b.ChecksState) && (!isFailed(a.ChecksState) || newHead) {
		out = append(out, "checksFailed")
	}
	if a.ChecksState != "SUCCESS" && b.ChecksState == "SUCCESS" {
		out = append(out, "checksPassed")
	}
	if a.V < Version {
		return out
	}
	if a.ReviewDecision != "CHANGES_REQUESTED" && b.ReviewDecision == "CHANGES_REQUESTED" {
		out = append(out, "changesRequested")
	}
	if a.ReviewDecision != "APPROVED" && b.ReviewDecision == "APPROVED" {
		out = append(out, "approved")
	}
	return out
}

// ConflictStarted reports a branch going from a clean rebase to a conflicting one.
func ConflictStarted(prev, cur string) bool {
	var a, b ConflictSnap
	return DecodeConflict(prev, &a) && DecodeConflict(cur, &b) && !a.Conflict && b.Conflict
}
