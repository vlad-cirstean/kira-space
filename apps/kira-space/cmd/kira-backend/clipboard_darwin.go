package main

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/imageclip"
	"github.com/kirathecat/kira-studio/internal/sidecar"
)

// proofPasteboard writes NSPasteboard here: it takes several images and needs no run loop.
func proofPasteboard(*sidecar.Server) bridge.ProofClipboard {
	return imageclip.New(func(write func()) { write() })
}
