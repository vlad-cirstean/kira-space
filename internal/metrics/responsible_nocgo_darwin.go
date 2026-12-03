//go:build darwin && !cgo

package metrics

// Fails closed exactly as the real cgo implementation does on an unresolved pid — -1 under
// includeHelper's rule means "exclude", under-counting rather than over-counting.
const responsibilityTracked = true

func responsiblePID(pid int32) int32 {
	return -1
}
