#import <LocalAuthentication/LocalAuthentication.h>
#include <dispatch/dispatch.h>

// DeviceOwnerAuthentication allows Touch ID, Apple Watch or the password.
int kira_auth_available(void) {
    @autoreleasepool {
        LAContext *context = [[LAContext alloc] init];
        NSError *error = nil;
        return [context canEvaluatePolicy:LAPolicyDeviceOwnerAuthentication error:&error] ? 1 : 0;
    }
}

// 0 granted, 1 refused, 2 the system cannot ask, 3 timed out. `failed` gets the LAError code.
int kira_auth_evaluate(const char *reason, double limitSeconds, long *failed) {
    @autoreleasepool {
        LAContext *context = [[LAContext alloc] init];
        NSError *unavailable = nil;
        if (![context canEvaluatePolicy:LAPolicyDeviceOwnerAuthentication error:&unavailable]) {
            *failed = (long)unavailable.code;
            return 2;
        }
        __block int result = 1;
        __block long code = 0;
        dispatch_semaphore_t answered = dispatch_semaphore_create(0);
        [context evaluatePolicy:LAPolicyDeviceOwnerAuthentication
                localizedReason:[NSString stringWithUTF8String:reason]
                          reply:^(BOOL success, NSError *error) {
            if (success) {
                result = 0;
            } else {
                code = (long)error.code;
                // Any other failure is a refusal, so that no confirmation replaces the sheet.
                switch (error.code) {
                    case LAErrorPasscodeNotSet:
                    case LAErrorBiometryNotAvailable:
                    case LAErrorBiometryNotEnrolled:
                        result = 2;
                        break;
                    default:
                        result = 1;
                }
            }
            dispatch_semaphore_signal(answered);
        }];
        dispatch_time_t deadline =
            dispatch_time(DISPATCH_TIME_NOW, (int64_t)(limitSeconds * NSEC_PER_SEC));
        if (dispatch_semaphore_wait(answered, deadline) != 0) {
            [context invalidate];
            return 3;
        }
        *failed = code;
        return result;
    }
}
