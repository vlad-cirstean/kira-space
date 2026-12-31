package crsnap

import "encoding/json"

// Version is the snapshot layout. v1 lacked ReviewDecision; it still decodes, and Transitions skips
// the review comparisons against it. Any other version is never compared.
const Version = 2

// CRSnap is a branch's observed change request; Present false means none.
type CRSnap struct {
	V           int    `json:"v"`
	Present     bool   `json:"present"`
	Number      int    `json:"number,omitempty"`
	State       string `json:"state,omitempty"` // open | draft | merged | closed
	Title       string `json:"title,omitempty"`
	ChecksState string `json:"checksState,omitempty"`
	// ReviewDecision is "" | APPROVED | CHANGES_REQUESTED | REVIEW_REQUIRED.
	ReviewDecision string `json:"reviewDecision,omitempty"`
	// Head is the request's head commit; a row stored without it stays silent on a new one.
	Head string `json:"head,omitempty"`
}

// ConflictSnap is whether a branch's rebase on its base was last seen to conflict.
type ConflictSnap struct {
	V        int  `json:"v"`
	Conflict bool `json:"conflict"`
}

// Encode returns the stored form, stamped with the current Version.
func (s ConflictSnap) Encode() string { s.V = Version; return marshal(s) }

// DecodeConflict reads a stored conflict snapshot; false when unreadable or of an unknown version.
func DecodeConflict(stored string, v *ConflictSnap) bool {
	return decode(stored, v, func(s ConflictSnap) int { return s.V })
}

// ChecksRunning reports an open or draft change request whose checks have not ended.
func (s CRSnap) ChecksRunning() bool {
	return s.Live() &&
		(s.ChecksState == "PENDING" || s.ChecksState == "EXPECTED")
}

// Failed reports checks that ended in failure.
func (s CRSnap) Failed() bool { return s.Present && isFailed(s.ChecksState) }

// Live reports an open or draft change request.
func (s CRSnap) Live() bool { return s.Present && (s.State == "open" || s.State == "draft") }

// Encode returns the stored form, stamped with the current Version.
func (s CRSnap) Encode() string { s.V = Version; return marshal(s) }

// marshal cannot fail: every snapshot field is a plain value type.
func marshal(v any) string {
	b, _ := json.Marshal(v)
	return string(b)
}

// decode fills v from stored; ok is false for unreadable JSON or another version.
func decode[T any](stored string, v *T, version func(T) int) bool {
	if err := json.Unmarshal([]byte(stored), v); err != nil {
		return false
	}
	return version(*v) == Version || version(*v) == 1
}

// DecodeCR reads a stored change request snapshot; false when unreadable or of an unknown version.
func DecodeCR(stored string, v *CRSnap) bool {
	return decode(stored, v, func(s CRSnap) int { return s.V })
}
