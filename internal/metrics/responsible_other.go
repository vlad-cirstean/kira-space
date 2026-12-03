//go:build !darwin

package metrics

const responsibilityTracked = false

// responsiblePID has no equivalent outside macOS's XPC responsibility tracking.
func responsiblePID(pid int32) int32 {
	return -1
}
