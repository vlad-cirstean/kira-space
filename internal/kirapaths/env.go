package kirapaths

import "os"

// IsDev reports an unpackaged build, the only home of the dev menu and DevTools; it keys off the
// "production" tag packaging always passes.
func IsDev() bool {
	if isProductionBuild {
		return false
	}
	if v, ok := os.LookupEnv("KIRA_DEV"); ok {
		return v != "0" && v != "false"
	}
	return true
}
