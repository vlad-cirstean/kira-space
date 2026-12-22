package appshell

import "github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"

// PlainDialogs is the dialog set in plain parameters: internal/shell.Dialogs under Wails, the host
// calls under the sidecar.
type PlainDialogs interface {
	SaveFile(directory, filename string) (string, error)
	OpenFile(title, filterName, filterPattern string) (string, error)
	OpenMultipleFiles(title, filterName, filterPattern string) ([]string, error)
	OpenDirectory(title string) (string, error)
}

// Dialogs adapts PlainDialogs to the bound bridge.Dialogs interface; bridge.OpenDirectoryRequest is
// a Wails-bound type, so it stays here.
type Dialogs struct {
	d PlainDialogs
}

// NewDialogs wraps d to satisfy this app's bridge.Dialogs.
func NewDialogs(d PlainDialogs) *Dialogs {
	return &Dialogs{d: d}
}
func (a *Dialogs) SaveFile(req bridge.SaveFileRequest) (string, error) {
	return a.d.SaveFile(req.Directory, req.Filename)
}

func (a *Dialogs) OpenDirectory(req bridge.OpenDirectoryRequest) (string, error) {
	return a.d.OpenDirectory(req.Title)
}

func (a *Dialogs) OpenFile(req bridge.OpenFileRequest) (string, error) {
	return a.d.OpenFile(req.Title, req.FilterName, req.FilterPattern)
}

func (a *Dialogs) OpenFiles(req bridge.OpenFilesRequest) ([]string, error) {
	return a.d.OpenMultipleFiles(req.Title, req.FilterName, req.FilterPattern)
}
