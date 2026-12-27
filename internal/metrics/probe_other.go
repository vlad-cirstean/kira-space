//go:build !darwin || !cgo

package metrics

import "github.com/shirou/gopsutil/v4/process"

func defaultProbe(pid int32) (procSample, bool) {
	p, err := process.NewProcess(pid)
	if err != nil {
		return procSample{}, false
	}
	mi, err := p.MemoryInfo()
	if err != nil || mi == nil {
		return procSample{}, false
	}
	times, err := p.Times()
	if err != nil {
		return procSample{}, false
	}
	createTime, err := p.CreateTime()
	if err != nil {
		return procSample{}, false
	}
	return procSample{cpuSeconds: times.User + times.System, memBytes: mi.RSS, createTime: createTime}, true
}
