package shell

import "github.com/kirathecat/kira-studio/internal/ipcerr"

// Every method returns "" for a cancelled dialog, the only cancel signal Wails gives: ("", false,
// err) on failure, ("", true, nil) when cancelled, else (path, false, nil).
func ChooseFolder(open func(title string) (string, error), title string) (path string, canceled bool, err error) {
	path, err = open(title)
	if err != nil {
		return "", false, ipcerr.Internal(err.Error())
	}
	if path == "" {
		return "", true, nil
	}
	return path, false, nil
}
