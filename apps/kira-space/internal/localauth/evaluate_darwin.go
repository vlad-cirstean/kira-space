//go:build darwin && cgo

// LocalAuthentication.framework's LAContext over cgo, logic-free (Authorize's decision table is in
// localauth.go); builds only on macOS.
package localauth

/*
#cgo CFLAGS: -x objective-c -fobjc-arc
#cgo LDFLAGS: -framework LocalAuthentication -framework Foundation

#import <LocalAuthentication/LocalAuthentication.h>
#include <dispatch/dispatch.h>
#include <stdlib.h>

// kira_can_evaluate probes availability (canEvaluatePolicy) before any prompt, so a Mac without
// Touch ID or login password never tries evaluatePolicy; returns 1 if possible.
static int kira_can_evaluate(void) {
	LAContext *context = [[LAContext alloc] init];
	NSError *error = nil;
	return [context canEvaluatePolicy:LAPolicyDeviceOwnerAuthentication error:&error] ? 1 : 0;
}

// kira_authorize blocks on -[LAContext evaluatePolicy:localizedReason:reply:];
// LAPolicyDeviceOwnerAuthentication allows Touch ID, Apple Watch or password. The wait is a
// dispatch_semaphore_t signalled from the reply block, since a Go closure could outlive its caller.
// Never reach it through application.InvokeSync: the modal sheet would deadlock the main thread.
// Returns 0 granted, 1 cancelled/denied, 2 unavailable, 3 timed out.
static int kira_authorize(const char *reason, double timeoutSeconds) {
	LAContext *context = [[LAContext alloc] init];

	NSError *availError = nil;
	if (![context canEvaluatePolicy:LAPolicyDeviceOwnerAuthentication error:&availError]) {
		return 2;
	}

	__block int result = 3;
	dispatch_semaphore_t sem = dispatch_semaphore_create(0);
	NSString *nsReason = [NSString stringWithUTF8String:reason];

	[context evaluatePolicy:LAPolicyDeviceOwnerAuthentication
	         localizedReason:nsReason
	                   reply:^(BOOL success, NSError *error) {
		result = success ? 0 : 1;
		dispatch_semaphore_signal(sem);
	}];

	dispatch_time_t deadline = dispatch_time(DISPATCH_TIME_NOW, (int64_t)(timeoutSeconds * NSEC_PER_SEC));
	if (dispatch_semaphore_wait(sem, deadline) != 0) {
		return 3;
	}
	return result;
}
*/
import "C"

import (
	"errors"
	"unsafe"
)

// authorizeTimeoutSeconds is generous, as the person paces the prompt; it only keeps a wedged call
// from hanging the goroutine.
const authorizeTimeoutSeconds = 120

// Evaluate is this platform's EvaluateFunc.
func Evaluate(reason string) (Outcome, error) {
	cReason := C.CString(reason)
	defer C.free(unsafe.Pointer(cReason))

	switch C.kira_authorize(cReason, C.double(authorizeTimeoutSeconds)) {
	case 0:
		return Granted, nil
	case 1:
		return Cancelled, nil
	case 2:
		return Unavailable, nil
	default:
		return Unavailable, errors.New("localauth: the local authentication prompt did not answer within the timeout")
	}
}

// Available is this platform's AvailableFunc.
func Available() bool {
	return C.kira_can_evaluate() != 0
}
