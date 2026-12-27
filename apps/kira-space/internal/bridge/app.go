package bridge

import (
	"runtime"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appcore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/buildinfo"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/config"
	"github.com/kirathecat/kira-studio/internal/appupdate"
)

// AppInfo reports app and Go versions.
type AppInfo struct {
	AppVersion string `json:"appVersion"`
	Go         string `json:"go"`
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
		KiraHome:   config.KiraSpaceHome(),
		RepoURL:    appupdate.RepoURL,
	}, nil
}
