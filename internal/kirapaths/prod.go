//go:build production

package kirapaths

// isProductionBuild mirrors the "production" build tag the packaging path always passes
// (scripts/package-app.sh).
const isProductionBuild = true

func requireTestHome(string) {}
