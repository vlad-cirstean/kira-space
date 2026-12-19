// Package updates snapshots a task branch's change request and names the transitions between two
// snapshots that the timeline records.
package updates

func isFailed(checks string) bool { return checks == "FAILURE" || checks == "ERROR" }

// Transitions names what moved between two stored change request snapshots, in a fixed order:
// opened, merged, checksFailed, checksPassed. It is nil when either snapshot is unreadable or of
// another version.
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
	if !isFailed(a.ChecksState) && isFailed(b.ChecksState) {
		out = append(out, "checksFailed")
	}
	if a.ChecksState != "SUCCESS" && b.ChecksState == "SUCCESS" {
		out = append(out, "checksPassed")
	}
	return out
}
