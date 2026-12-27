//go:build !loopbacklan

package main

import "github.com/kirathecat/kira-studio/apps/kira-space/internal/appwire"

// overrideNetwork leaves the phone server on the host's real network.
func overrideNetwork(*appwire.Options) {}
