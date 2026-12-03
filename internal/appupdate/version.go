package appupdate

import (
	"runtime"
	"strings"

	"golang.org/x/mod/semver"
)

// devVersions are the three literals an untagged build can report (buildinfo.go, Taskfile.yml,
// build/config.yml). Such a build makes no check and no request: nothing meaningful to compare, and
// `go test` or `wails3 task dev` must never reach the network.
var devVersions = map[string]struct{}{
	"0.0.0":         {},
	"0.0.0-dev":     {},
	"0.0.0-unknown": {},
}

func isReleaseBuild(v string) bool {
	if _, dev := devVersions[v]; dev {
		return false
	}
	return semver.IsValid(normalize(v))
}

// normalize turns both "1.3.0" (buildinfo's shape) and "v1.3.0" (a tag's shape) into "v1.3.0",
// which is the only form x/mod/semver accepts.
func normalize(v string) string { return "v" + strings.TrimPrefix(v, "v") }

// macAsset is the one shipped artifact; scripts/install.sh's ASSET must equal it (S11 in
// scripts/verify-packaging.sh checks).
const macAsset = "kira-space-macos-arm64.dmg"

// platformAsset is the release asset this build installs; other platforms have none, so no
// update is offered there.
func platformAsset() string {
	if runtime.GOOS == "darwin" && runtime.GOARCH == "arm64" {
		return macAsset
	}
	return ""
}

const releaseIndexAsset = "kira-space-releases.txt"
