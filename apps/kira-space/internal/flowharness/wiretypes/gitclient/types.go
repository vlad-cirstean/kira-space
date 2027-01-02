// Package gitclient is the test copy of the wire types of apps/kira-space/internal/gitclient.
package gitclient

type GitStatus struct {
	Kind      string   `json:"kind"`
	Path      string   `json:"path,omitempty"`
	Version   string   `json:"version,omitempty"`
	Probed    []string `json:"probed,omitempty"`
	Detected  string   `json:"detected,omitempty"`
	Required  string   `json:"required,omitempty"`
	SettingID string   `json:"settingId,omitempty"`
	Reason    string   `json:"reason,omitempty"`
}

type HeadState struct {
	Kind string `json:"kind"`
	Name string `json:"name,omitempty"`
	SHA  string `json:"sha,omitempty"`
}

type RepoSummary struct {
	RepoID           string    `json:"repoId"`
	Root             string    `json:"root"`
	GitDir           string    `json:"gitDir"`
	CommonDir        string    `json:"commonDir"`
	IsBare           bool      `json:"isBare"`
	IsLinkedWorktree bool      `json:"isLinkedWorktree"`
	Head             HeadState `json:"head"`
}

const RequiredVersion = "2.38.0"
const GitPathSettingID = "git.path"
const ShortSHALen = 7
