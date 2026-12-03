package sqs

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters/awscfg"
)

// mapError wraps awscfg.MapError so a future divergence has a place to live.
func mapError(err error) *adapters.Error {
	return awscfg.MapError(err)
}
