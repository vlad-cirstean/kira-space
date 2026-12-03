//go:build !darwin || !cgo

package metrics

func defaultProbe(pid int32) (procSample, bool) {
	return gopsutilProbe(pid)
}
