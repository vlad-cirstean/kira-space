package editorlaunch

import (
	"os"
	"os/exec"
	"runtime"
)

// VSCode opens paths in the user's VS Code.
type VSCode struct{}

// Open starts VS Code detached with paths as argv, never waiting for or killing it; Locate runs
// each call.
func (VSCode) Open(paths []string) error {
	home, _ := os.UserHomeDir()
	bin, err := Locate(runtime.GOOS, home, os.Getenv)
	if err != nil {
		return err
	}
	cmd := exec.Command(bin, paths...)
	cmd.Env = childEnv()
	detach(cmd)
	if err := cmd.Start(); err != nil {
		return err
	}
	go func() { _ = cmd.Wait() }()
	return nil
}
