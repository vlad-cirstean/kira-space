// Package appsettings holds the settings sections both apps' storage/model/settings.go share: Appearance and ValidLogLevel.
// Each app's Settings composes Appearance alongside its own per-app sections and its own diagnostic-log key.
package appsettings

import "fmt"

// Appearance is both apps' AppearanceSettings minus the two leaves only Kira Space's git module uses (inlineBlame,
// dateFormat), which its storage/model.Appearance adds.
type Appearance struct {
	FontFamily  string `json:"fontFamily"`
	FontSize    int    `json:"fontSize"`
	RowDensity  string `json:"rowDensity"`
	WordWrap    bool   `json:"wordWrap"`
	RowColoring bool   `json:"rowColoring"`
}

// AppearancePatch mirrors Appearance's `.partial()` shape: every leaf optional, present only when the caller means to change it.
type AppearancePatch struct {
	FontFamily  *string `json:"fontFamily,omitempty"`
	FontSize    *int    `json:"fontSize,omitempty"`
	RowDensity  *string `json:"rowDensity,omitempty"`
	WordWrap    *bool   `json:"wordWrap,omitempty"`
	RowColoring *bool   `json:"rowColoring,omitempty"`
}

// DefaultAppearance mirrors packages/shared/domain/settings.ts's defaultSettings.appearance.
func DefaultAppearance() Appearance {
	return Appearance{
		FontFamily:  "Menlo, monospace",
		FontSize:    12,
		RowDensity:  "comfortable",
		WordWrap:    true,
		RowColoring: true,
	}
}

// ValidRowDensity mirrors settings.ts's rowDensitySchema.
func ValidRowDensity(v string) bool {
	return v == "compact" || v == "comfortable"
}

// ValidLogLevel mirrors settings.ts's logLevelSchema enum; every log-level leaf of either app validates against it.
func ValidLogLevel(v string) bool {
	switch v {
	case "off", "error", "warn", "info", "debug":
		return true
	default:
		return false
	}
}

// InRange returns a predicate matching settings.ts's z.number().int().min(lo).max(hi).
func InRange(lo, hi int) func(int) bool {
	return func(v int) bool { return v >= lo && v <= hi }
}

// ValidateAppearance mirrors upsertAppearanceSection's own leaf list (repo.go) — same set, so the
// two stay in step as one commit.
func ValidateAppearance(a *AppearancePatch) error {
	if a == nil {
		return nil
	}
	if a.RowDensity != nil && !ValidRowDensity(*a.RowDensity) {
		return fmt.Errorf("appsettings: appearance.rowDensity: invalid value %q", *a.RowDensity)
	}
	return nil
}
