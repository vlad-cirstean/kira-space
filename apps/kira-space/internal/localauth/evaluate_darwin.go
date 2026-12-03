//go:build darwin && cgo

// This file wraps LocalAuthentication.framework's LAContext over cgo, logic-free by design (Authorize's
// decision table is in localauth.go, covered on Linux). It cannot be built outside macOS ("clang: error:
// unsupported option '-arch'").
package localauth

/*
#cgo CFLAGS: -x objective-c -fobjc-arc
#cgo LDFLAGS: -framework LocalAuthentication -framework Foundation

#import <LocalAuthentication/LocalAuthentication.h>
#include <dispatch/dispatch.h>
#include <stdlib.h>

// kira_can_evaluate is the synchronous availability probe (LAContext.canEvaluatePolicy:error:), called by
// Available() before any prompt, so a Mac with no Touch ID and no login password (or in Screen Sharing)
// never attempts evaluatePolicy. Returns 1 if LAPolicyDeviceOwnerAuthentication can be evaluated, else 0.
static int kira_can_evaluate(void) {
	LAContext *context = [[LAContext alloc] init];
	NSError *error = nil;
	return [context canEvaluatePolicy:LAPolicyDeviceOwnerAuthentication error:&error] ? 1 : 0;
}

// kira_authorize wraps the asynchronous -[LAContext evaluatePolicy:localizedReason:reply:] in one blocking
// call. LAPolicyDeviceOwnerAuthentication (not …WithBiometrics) is Touch ID, Apple Watch or the account
// password, as the machine allows.
//
// The wait is a dispatch_semaphore_t signalled from the reply block, not a poll or Go callback: a Go
// closure handed to the block could run after its caller returned. evaluate() must never be reached through
// application.InvokeSync: the system sheet is modal on the main thread, so that would deadlock the UI
// against its own prompt.
//
// Returns 0 granted, 1 cancelled/denied, 2 unavailable, 3 timed out (a defensive bound; evaluatePolicy
// always replies).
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

// authorizeTimeoutSeconds bounds kira_authorize's wait for evaluatePolicy's reply block —
// generous, since a real Touch ID/password prompt is paced by the person answering it, not by the
// OS: this exists only so a wedged call can never hang the calling goroutine forever, not to rush
// the user through it.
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
