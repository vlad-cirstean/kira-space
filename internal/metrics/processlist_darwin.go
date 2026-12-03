//go:build darwin && cgo

package metrics

/*
#include <libproc.h>
*/
import "C"

import (
	"errors"
	"unsafe"
)

const pidPathBufSize = 4 * 1024

// A pid whose path cannot be read is skipped, exactly as the gopsutil-based path does —
// proc_pidpath failing *is* the liveness answer AppProcessSet needs, no separate existence check
// required.
func listProcesses() ([]procEntry, error) {
	sizeBytes := C.proc_listpids(C.PROC_ALL_PIDS, 0, nil, 0)
	if sizeBytes <= 0 {
		return nil, errors.New("metrics: proc_listpids sizing call failed")
	}

	pidSize := C.int(unsafe.Sizeof(C.pid_t(0)))
	capacity := sizeBytes/pidSize + 64
	buf := make([]C.pid_t, capacity)

	n := C.proc_listpids(C.PROC_ALL_PIDS, 0, unsafe.Pointer(&buf[0]), capacity*pidSize)
	if n <= 0 {
		return nil, errors.New("metrics: proc_listpids failed")
	}
	pids := buf[:n/pidSize]

	pathBuf := make([]C.char, pidPathBufSize)
	entries := make([]procEntry, 0, len(pids))
	for _, pid := range pids {
		var exe string
		ret := C.proc_pidpath(pid, unsafe.Pointer(&pathBuf[0]), pidPathBufSize)
		if ret > 0 {
			exe = C.GoStringN(&pathBuf[0], ret)
		}
		var info C.struct_proc_bsdinfo
		infoLen := C.proc_pidinfo(pid, C.PROC_PIDTBSDINFO, 0, unsafe.Pointer(&info), C.int(unsafe.Sizeof(info)))
		infoOK := int(infoLen) == int(unsafe.Sizeof(info))
		// Drop only when both fail: an exe-less entry still keeps a parent chain intact.
		if ret <= 0 && !infoOK {
			continue
		}
		entries = append(entries, procEntry{pid: int32(pid), ppid: int32(info.pbi_ppid), exe: exe})
	}
	return entries, nil
}
