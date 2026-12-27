package main

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/internal/sidecar/hostadapter"
)

// dialogs adapts the host's plain-parameter dialogs to bridge.Dialogs, whose request types are part
// of the wire.
type dialogs struct {
	d hostadapter.Dialogs
}

func (a dialogs) SaveFile(req bridge.SaveFileRequest) (string, error) {
	return a.d.SaveFile(req.Directory, req.Filename)
}

func (a dialogs) OpenDirectory(req bridge.OpenDirectoryRequest) (string, error) {
	return a.d.OpenDirectory(req.Title)
}

func (a dialogs) OpenFile(req bridge.OpenFileRequest) (string, error) {
	return a.d.OpenFile(req.Title, req.FilterName, req.FilterPattern)
}

func (a dialogs) OpenFiles(req bridge.OpenFilesRequest) ([]string, error) {
	return a.d.OpenMultipleFiles(req.Title, req.FilterName, req.FilterPattern)
}
