//go:build !production

package kirapaths

import "testing"

// isProductionBuild is false for every non-packaging build (dev, test, this Linux sandbox).
const isProductionBuild = false

// requireTestHome fails a test binary that would resolve an app home from $HOME, the real user's
// data; tests set the env var, or testx.RunWithTempHomes does.
func requireTestHome(envVar string) {
	if testing.Testing() {
		panic("kirapaths: " + envVar + " unset in a test binary; call testx.RunWithTempHomes from TestMain")
	}
}
