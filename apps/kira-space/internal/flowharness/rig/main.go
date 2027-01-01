// Package rig is what both flow harnesses stand on: temporary homes, real git repositories and
// servers, the Docker engine and the fakes that need no app type. It imports no app package.
package rig

import (
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"testing"

	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/loginshell"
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

// buildEnv is the environment before isolateGit: a build needs the machine's git settings, such as
// safe.directory, to stamp the checkout's revision.
var buildEnv []string

// isolateGit keeps the machine's git configuration and repository variables away from the git this
// process runs, so commit ids and results are the same everywhere. It returns the directory of the
// configuration, for the caller to remove.
func isolateGit() (string, error) {
	buildEnv = os.Environ()
	kept := map[string]bool{}
	for _, kv := range loginshell.ScrubGitEnv(buildEnv) {
		kept[kv] = true
	}
	for _, kv := range buildEnv {
		if !kept[kv] {
			name, _, _ := strings.Cut(kv, "=")
			if err := os.Unsetenv(name); err != nil {
				return "", err
			}
		}
	}
	dir, err := os.MkdirTemp("", "ksf-git-")
	if err != nil {
		return "", err
	}
	global := filepath.Join(dir, "gitconfig")
	// The default ignore and attributes files are outside the global configuration's reach.
	config := gitConfig + "[core]\n\texcludesFile = /dev/null\n\tattributesFile = /dev/null\n"
	if err := os.WriteFile(global, []byte(config), 0o644); err != nil {
		return dir, err
	}
	return dir, errors.Join(os.Setenv("GIT_CONFIG_GLOBAL", global), os.Setenv("GIT_CONFIG_NOSYSTEM", "1"))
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
	dir, err := isolateGit()
	if err != nil {
		fmt.Fprintln(os.Stderr, "rig: git environment:", err)
		return 1
	}
	defer func() { _ = os.RemoveAll(dir) }()
	code := testx.RunWithTempHomes(m)
	RemoveTemplates()
	exitMu.Lock()
	defer exitMu.Unlock()
	for _, fn := range atExits {
		fn()
	}
	return code
}
