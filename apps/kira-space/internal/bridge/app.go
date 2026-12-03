package bridge

import (
	"runtime"
	"runtime/debug"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appcore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/buildinfo"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/config"
	"github.com/kirathecat/kira-studio/internal/appupdate"
)

// wailsModulePath is the module debug.ReadBuildInfo reports the pinned Wails dependency under, so the version
// tracks go.mod. -trimpath and -buildvcs=false do not strip it, so this works in the packaged binary.
const wailsModulePath = "github.com/wailsapp/wails/v3"

func wailsVersion() string {
	bi, ok := debug.ReadBuildInfo()
	if !ok {
		return "unknown"
	}
	for _, dep := range bi.Deps {
		if dep.Path == wailsModulePath {
			return dep.Version
		}
	}
	return "unknown"
}

// AppInfo reports go and wails versions; Wails has no Chromium, Electron or Node version.
type AppInfo struct {
	AppVersion string `json:"appVersion"`
	Go         string `json:"go"`
	Wails      string `json:"wails"`
	KiraHome   string `json:"kiraHome"`
	RepoURL    string `json:"repoUrl"`
}

// AppService reports app and runtime build info.
type AppService struct {
	Deps appcore.Deps
}

func (s *AppService) Info() (AppInfo, error) {
	return AppInfo{
		AppVersion: buildinfo.Version,
		Go:         runtime.Version(),
		Wails:      wailsVersion(),
		KiraHome:   config.KiraSpaceHome(),
		RepoURL:    appupdate.RepoURL,
	}, nil
}
