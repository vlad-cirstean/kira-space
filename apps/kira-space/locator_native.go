//go:build !server

package main

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/cliprobe"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
)

func platformLocator() cliprobe.Locator { return gitclient.NewPlatformLocator() }
