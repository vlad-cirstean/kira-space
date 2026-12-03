// Command fakeclaude is the fake claude/gh CLI as a binary: the e2e-real fixture links it as claude
// and gh in the server's bin dir; the executable name picks the tool.
package main

import (
	"os"
	"path/filepath"

	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
)

func main() {
	os.Exit(fakeagent.Run(filepath.Base(os.Args[0]), os.Args[1:]))
}
