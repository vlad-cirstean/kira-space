package kirapaths

import "os"

// IsDev reports an unpackaged build (development or test), the only place the dev menu and DevTools
// exist. isProductionBuild is the same "production" tag the packaging path always passes and
// app.Env.Info().Debug keys off, so a shipped build cannot disagree with itself.
func IsDev() bool {
	if isProductionBuild {
		return false
	}
	if v, ok := os.LookupEnv("KIRA_DEV"); ok {
		return v != "0" && v != "false"
	}
	return true
}
