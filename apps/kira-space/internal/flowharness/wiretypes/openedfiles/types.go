// Package openedfiles is the test copy of the wire types of apps/kira-space/internal/openedfiles.
package openedfiles

type Target struct {
	Path    string `json:"path"`
	RepoID  string `json:"repoId"`
	RelPath string `json:"relPath"`
	Line    int    `json:"line,omitempty"`
	Col     int    `json:"col,omitempty"`
}

const WindowKeyPrefix = "files-"
const ChannelArrived = "kira:openedFiles:arrived"
