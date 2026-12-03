package kirapaths

import "os"

// IsDev mirrors src/main/env.ts's `!app.isPackaged`: unpackaged means development or test, the only place the dev menu and DevTools
// exist. isProductionBuild (prod.go/prod_default.go) is the same "production" build tag the packaging path always passes and
// app.Env.Info().Debug keys off, so a shipped build cannot disagree with itself about being a dev build. KIRA_DEV overrides only a
// non-production build, which this Linux sandbox needs since a plain wails3-built binary never sits inside a .app bundle; it is
// inert once isProductionBuild is true. Each app's config.IsDev() is a one-line wrapper over this.
func IsDev() bool {
	if isProductionBuild {
		return false
	}
	if v, ok := os.LookupEnv("KIRA_DEV"); ok {
		return v != "0" && v != "false"
	}
	return true
}
