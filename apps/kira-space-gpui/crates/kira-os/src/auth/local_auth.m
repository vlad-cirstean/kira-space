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

// 0 granted, 1 the person said no, 2 the system cannot ask, 3 timed out.
int kira_auth_evaluate(const char *reason, double limitSeconds) {
    @autoreleasepool {
        LAContext *context = [[LAContext alloc] init];
        NSError *unavailable = nil;
        if (![context canEvaluatePolicy:LAPolicyDeviceOwnerAuthentication error:&unavailable]) {
            return 2;
        }
        __block int result = 2;
        dispatch_semaphore_t answered = dispatch_semaphore_create(0);
        [context evaluatePolicy:LAPolicyDeviceOwnerAuthentication
                localizedReason:[NSString stringWithUTF8String:reason]
                          reply:^(BOOL success, NSError *error) {
            if (success) {
                result = 0;
            } else {
                switch (error.code) {
                    case LAErrorUserCancel:
                    case LAErrorUserFallback:
                    case LAErrorSystemCancel:
                    case LAErrorAppCancel:
                    case LAErrorAuthenticationFailed:
                        result = 1;
                        break;
                    default:
                        result = 2;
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
        return result;
    }
}
