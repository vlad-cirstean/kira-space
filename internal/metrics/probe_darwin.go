//go:build darwin && cgo

package metrics

/*
#include <libproc.h>
#include <mach/mach_time.h>
#include <string.h>
#include <errno.h>

// kira_probe_rusage wraps proc_pid_rusage(RUSAGE_INFO_V2) with out-parameters of unambiguous C
// types, so the Go side never has to reason about rusage_info_t's own pointer indirection — its
// header declares "rusage_info_t *buffer" for what every real caller (Apple's own sample code,
// gopsutil's dynamically-loaded call in IOCountersWithContext) passes as a plain pointer to the
// version struct; the cast below matches that established, working convention. Returns 0 on
// success, or the raw errno on failure — notably EPERM, a real possibility for this app's own
// helper processes, not merely hypothetical — captured immediately
// after the syscall so a goroutine reschedule onto a different OS thread can never read a stale
// value (the reason gopsutil's own equivalent call bothers with runtime.LockOSThread).
static int kira_probe_rusage(pid_t pid, uint64_t *user_time, uint64_t *system_time,
                              uint64_t *phys_footprint, uint64_t *start_abstime) {
	struct rusage_info_v2 ri;
	memset(&ri, 0, sizeof(ri));
	if (proc_pid_rusage(pid, RUSAGE_INFO_V2, (rusage_info_t *)&ri) != 0) {
		return errno;
	}
	*user_time = ri.ri_user_time;
	*system_time = ri.ri_system_time;
	*phys_footprint = ri.ri_phys_footprint;
	*start_abstime = ri.ri_proc_start_abstime;
	return 0;
}

// kira_probe_taskinfo is kira_probe_rusage's EPERM fallback: proc_pidinfo(PROC_PIDTASKINFO) with
// its return value actually checked against sizeof(struct proc_taskinfo) — unlike gopsutil's own
// two calls to the same syscall (process_darwin.go's MemoryInfo/Times), which discard it entirely
// and return a zeroed, indistinguishable-from-real struct on failure (P7 F2). Returns 0 on success,
// -1 on failure.
static int kira_probe_taskinfo(pid_t pid, uint64_t *user_time, uint64_t *system_time,
                                uint64_t *resident_size) {
	struct proc_taskinfo pti;
	memset(&pti, 0, sizeof(pti));
	int n = proc_pidinfo(pid, PROC_PIDTASKINFO, 0, &pti, sizeof(pti));
	if (n != (int)sizeof(pti)) {
		return -1;
	}
	*user_time = pti.pti_total_user;
	*system_time = pti.pti_total_system;
	*resident_size = pti.pti_resident_size;
	return 0;
}

static void kira_mach_timebase(uint32_t *numer, uint32_t *denom) {
	struct mach_timebase_info info;
	mach_timebase_info(&info);
	*numer = info.numer;
	*denom = info.denom;
}
*/
import "C"

import (
	"log/slog"
	"sync"

	"github.com/shirou/gopsutil/v4/process"
)

// machTimebase is macOS's own tick->nanosecond ratio (mach_timebase_info(3)): 1/1 on x86_64, ~125/3
// on Apple silicon.
var machTimebase = sync.OnceValues(func() (numer, denom float64) {
	var n, d C.uint32_t
	C.kira_mach_timebase(&n, &d)
	if d == 0 { // never happens per Apple's own docs; a guaranteed non-zero divisor is cheap insurance
		return 1, 1
	}
	return float64(n), float64(d)
})

func machTicksToSeconds(ticks uint64) float64 {
	numer, denom := machTimebase()
	return float64(ticks) * numer / denom / 1e9
}

// epermLogged tracks pids whose proc_pid_rusage EPERM fallback was logged, so a stuck pid logs
// once, not every 5s tick.
var epermLogged sync.Map // map[int32]struct{}

// A pid returning EPERM falls back to taskinfoFallback, not a silent zero, which would spike
// lifetime CPU on recovery.
func defaultProbe(pid int32) (procSample, bool) {
	var userTime, systemTime, physFootprint, startAbstime C.uint64_t
	errno := C.kira_probe_rusage(C.pid_t(pid), &userTime, &systemTime, &physFootprint, &startAbstime)
	switch {
	case errno == 0:
		cpuSeconds := machTicksToSeconds(uint64(userTime)) + machTicksToSeconds(uint64(systemTime))
		return procSample{
			cpuSeconds: cpuSeconds,
			memBytes:   uint64(physFootprint),
			createTime: int64(startAbstime),
		}, true
	case errno == C.EPERM:
		if _, already := epermLogged.LoadOrStore(pid, struct{}{}); !already {
			slog.Warn("proc_pid_rusage: permission denied, falling back to RSS accounting", "scope", "metrics", "pid", pid)
		}
		return taskinfoFallback(pid)
	default:
		return procSample{}, false
	}
}

func taskinfoFallback(pid int32) (procSample, bool) {
	var userTime, systemTime, residentSize C.uint64_t
	if C.kira_probe_taskinfo(C.pid_t(pid), &userTime, &systemTime, &residentSize) != 0 {
		return procSample{}, false
	}
	createTime, ok := gopsutilCreateTime(pid)
	if !ok {
		return procSample{}, false
	}
	cpuSeconds := machTicksToSeconds(uint64(userTime)) + machTicksToSeconds(uint64(systemTime))
	return procSample{cpuSeconds: cpuSeconds, memBytes: uint64(residentSize), createTime: createTime}, true
}

// gopsutilCreateTime is the EPERM-fallback identity tag, from gopsutil.
func gopsutilCreateTime(pid int32) (int64, bool) {
	p, err := process.NewProcess(pid)
	if err != nil {
		return 0, false
	}
	ct, err := p.CreateTime()
	if err != nil {
		return 0, false
	}
	return ct, true
}
