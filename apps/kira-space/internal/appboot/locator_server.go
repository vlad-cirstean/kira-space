//go:build server

package appboot

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/cliprobe"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
)

// The -tags server build is test and sandbox only, never shipped: it resolves real git off macOS
// too.
func PlatformLocator() cliprobe.Locator { return gitclient.NewHostLocator() }
