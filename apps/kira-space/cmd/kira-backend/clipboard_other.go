//go:build !darwin

package main

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/internal/sidecar"
	"github.com/kirathecat/kira-studio/internal/sidecar/hostadapter"
)

// imageClipboard asks the shell, which writes one image.
func imageClipboard(server *sidecar.Server) bridge.ProofClipboard {
	return hostadapter.Clipboard{Host: server}
}
