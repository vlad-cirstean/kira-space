//go:build server || kiratest

package appboot

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/cliprobe"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
)

// The server and kiratest builds are test and sandbox only, never shipped: they resolve real git
// off macOS too.
func PlatformLocator() cliprobe.Locator { return gitclient.NewHostLocator() }
