//go:build !darwin || !cgo

package metrics

import "github.com/shirou/gopsutil/v4/process"

func listProcesses() ([]procEntry, error) {
	procs, err := process.Processes()
	if err != nil {
		return nil, err
	}
	entries := make([]procEntry, 0, len(procs))
	for _, p := range procs {
		// An unreadable exe keeps the entry (exe ""): a parent chain must not break.
		exe, _ := p.Exe()
		ppid, err := p.Ppid()
		if err != nil {
			continue
		}
		entries = append(entries, procEntry{pid: p.Pid, ppid: ppid, exe: exe})
	}
	return entries, nil
}
