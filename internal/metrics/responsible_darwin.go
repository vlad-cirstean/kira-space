//go:build darwin

package metrics

/*
#include <unistd.h>
extern pid_t responsibility_get_pid_responsible_for_pid(pid_t pid);
*/
import "C"

const responsibilityTracked = true

// Returns -1 if the pid has no distinct responsible process (e.g. a normal top-level app).
func responsiblePID(pid int32) int32 {
	return int32(C.responsibility_get_pid_responsible_for_pid(C.pid_t(pid)))
}
