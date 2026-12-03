// Command fakeclaude is the fake claude/gh CLI as a standalone binary: the e2e-real fixture builds
// it once and links it as claude and gh in the server's bin directory; the tool played is the
// executable's name.
package main

import (
	"os"
	"path/filepath"

	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
)

func main() {
	os.Exit(fakeagent.Run(filepath.Base(os.Args[0]), os.Args[1:]))
}
