package model

import (
	"github.com/kirathecat/kira-studio/internal/appstorage"
)

// WindowBounds is a screen rectangle shared by every window's geometry; a plain alias of
// appstorage.WindowBounds (identical fields and JSON tags).
type WindowBounds = appstorage.WindowBounds

// WindowRecord is one row of the `windows` table's identity/geometry columns: a durable,
// shell-minted identity for one workbench.
type WindowRecord = appstorage.WindowRecord

// WindowModes is this app's mode vocabulary; an unknown or removed mode degrades to Default via
// appstorage.WindowModes.Normalize.
var WindowModes = appstorage.WindowModes{Default: "git", Valid: []string{"git", "automations", "ade", "studio", "api", "docker"}}
