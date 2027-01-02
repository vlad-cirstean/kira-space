// Package filehandlers is the test copy of the wire types of apps/kira-space/internal/filehandlers.
package filehandlers

type App struct {
	Path     string `json:"path"`
	BundleID string `json:"bundleId"`
	Name     string `json:"name"`
}

type ExtStatus struct {
	Ext     string `json:"ext"`
	UTI     string `json:"uti"`
	State   string `json:"state"`
	Handler *App   `json:"handler"`
}

type Group struct {
	ID         string      `json:"id"`
	Extensions []ExtStatus `json:"extensions"`
}

type StatusResult struct {
	Supported bool    `json:"supported"`
	Groups    []Group `json:"groups"`
}

type SetArgs struct {
	Exts []string `json:"exts"`
	On   bool     `json:"on"`
}

type SetResult struct {
	Unrestored []string `json:"unrestored"`
}

const StateSelf = "self"
const StateOther = "other"
const StateNone = "none"
const StateUnavailable = "unavailable"
