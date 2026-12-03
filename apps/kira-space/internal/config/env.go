package config

import "github.com/kirathecat/kira-studio/internal/kirapaths"

// IsDev wraps kirapaths.IsDev, which holds the build-tag-gated logic (isProductionBuild, KIRA_DEV).
func IsDev() bool {
	return kirapaths.IsDev()
}
