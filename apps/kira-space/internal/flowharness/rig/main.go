// Package rig is what both flow harnesses stand on: temporary homes, real git repositories and
// servers, the Docker engine and the fakes that need no app type. It imports no app package.
package rig

import (
	"os"
	"path/filepath"
	"sync"
	"testing"

	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
)

var (
	exitMu  sync.Mutex
	atExits []func()
)

// AtExit runs fn once Main's tests are done.
func AtExit(fn func()) {
	exitMu.Lock()
	defer exitMu.Unlock()
	atExits = append(atExits, fn)
}

// Main is a flow package's TestMain body: os.Exit(rig.Main(m)). The test binary also plays the
// fake CLIs and the empty backend, by the name it was started as.
func Main(m *testing.M) int {
	switch name := filepath.Base(os.Args[0]); name {
	case "claude", "opencode", "gh", "kubectl", "docker", "fake-mcp", fakeagent.Persona:
		return fakeagent.Run(name, os.Args[1:])
	case EmptyBackend:
		return runEmptyBackend()
	}
	dockerHost = resolveDockerHost()
	code := testx.RunWithTempHomes(m)
	RemoveTemplates()
	exitMu.Lock()
	defer exitMu.Unlock()
	for _, fn := range atExits {
		fn()
	}
	return code
}
