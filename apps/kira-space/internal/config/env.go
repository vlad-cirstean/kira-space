package config

import "github.com/kirathecat/kira-studio/internal/kirapaths"

// IsDev is one-line wrapper — the build-tag-gated logic itself (isProductionBuild, KIRA_DEV) is
// repo-root internal/kirapaths, shared with Kira Studio, since it was byte-identical in both apps.
func IsDev() bool {
	return kirapaths.IsDev()
}
