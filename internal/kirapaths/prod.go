//go:build production

package kirapaths

// isProductionBuild mirrors the "production" build tag the packaging path always passes (build/darwin/Taskfile.yml
// BUILD_FLAGS), the tag that gates Wails' app.Env.Info().Debug.
const isProductionBuild = true

func requireTestHome(string) {}
