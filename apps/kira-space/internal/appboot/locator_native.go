//go:build !server && !kiratest

package appboot

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/cliprobe"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
)

// PlatformLocator resolves git for this build.
func PlatformLocator() cliprobe.Locator { return gitclient.NewPlatformLocator() }
