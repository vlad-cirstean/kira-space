package shell

import "github.com/wailsapp/wails/v3/pkg/application"

// SecurityOptions is the main window's hardened posture: every capability prompt denied except
// clipboard reads (copy actions), and no window.open without a user gesture.
type SecurityOptions struct {
	Permissions map[application.PermissionType]application.Permission
	Webview     application.MacWebviewPreferences
}

// Harden returns the locked-down posture every window uses; its one caller is window.go's Options,
// so it returns a value rather than mutating one.
func Harden() SecurityOptions {
	return SecurityOptions{
		Permissions: map[application.PermissionType]application.Permission{
			application.PermissionMicrophone:    application.PermissionDeny,
			application.PermissionCamera:        application.PermissionDeny,
			application.PermissionGeolocation:   application.PermissionDeny,
			application.PermissionNotifications: application.PermissionDeny,
			application.PermissionClipboardRead: application.PermissionAllow,
		},
		Webview: application.MacWebviewPreferences{
			JavaScriptCanOpenWindowsAutomatically: application.Disabled,
		},
	}
}
