//go:build darwin && !cgo

package metrics

// Fails closed like the cgo implementation on an unresolved pid: -1 means "exclude" under
// includeHelper, so it under-counts rather than over-counts.
const responsibilityTracked = true

func responsiblePID(pid int32) int32 {
	return -1
}
