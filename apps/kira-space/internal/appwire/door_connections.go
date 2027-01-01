package appwire

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
)

type connectionsDoor struct{}

// Removed does nothing: the core's rows of a connection go with its foreign keys.
func (connectionsDoor) Removed(door.IDs) {}
