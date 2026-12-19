// Package crsnap snapshots a task branch's change request and names the transitions between two
// snapshots that the timeline records.
package crsnap

func isFailed(checks string) bool { return checks == "FAILURE" || checks == "ERROR" }

// Transitions names what moved between two stored change request snapshots, in a fixed order:
// opened, merged, closed, checksFailed, checksPassed, changesRequested, approved. It is nil when
// either snapshot is unreadable or of an unknown version. A v1 prev has no review decision, so the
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
	if !isFailed(a.ChecksState) && isFailed(b.ChecksState) {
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
