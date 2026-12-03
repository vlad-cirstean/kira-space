//go:build production

package kirapaths

// isProductionBuild mirrors the "production" build tag the packaging path always passes
// (build/darwin/Taskfile.yml's BUILD_FLAGS) — the same tag that already gates Wails' own
// app.Env.Info().Debug.
const isProductionBuild = true

func requireTestHome(string) {}
