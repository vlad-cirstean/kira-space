package model

import (
	"github.com/kirathecat/kira-studio/internal/appstorage"
)

// WindowBounds is a plain screen rectangle, shared by every window's stored geometry — a plain
// alias of appstorage.WindowBounds (P107 I2-3: the two were already field-for-field identical,
// JSON tags included).
type WindowBounds = appstorage.WindowBounds

// WindowRecord is one row of the `windows` table's identity/geometry columns: a durable,
// shell-minted identity for one workbench.
type WindowRecord = appstorage.WindowRecord

// WindowModes is this app's own mode vocabulary (workbench/modes.ts's SpaceMode) — an unrecognised
// or since-removed mode degrades to Default via appstorage.WindowModes.Normalize rather than
// failing to read/write the row.
var WindowModes = appstorage.WindowModes{Default: "git", Valid: []string{"git", "automations", "ade", "studio", "api", "docker"}}
