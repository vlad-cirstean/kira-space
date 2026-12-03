package testx

import (
	"fmt"
	"os"
	"path/filepath"
	"testing"
)

// Child processes the tests spawn inherit it; the env var name is hardcoded because this repo-root
// package must not import app packages.
func RunWithTempHomes(m *testing.M) int {
	return runWithEnv(m, func(root string) map[string]string {
		return map[string]string{
			"KIRA_SPACE_HOME": filepath.Join(root, "space"),
		}
	})
}

// RunWithTempUserHome points HOME at a fresh temp dir for the whole test binary, for child
// processes (an interactive shell) that write dotfiles, and removes it after m runs.
func RunWithTempUserHome(m *testing.M) int {
	return runWithEnv(m, func(root string) map[string]string {
		return map[string]string{"HOME": root}
	})
}

func runWithEnv(m *testing.M, vars func(root string) map[string]string) int {
	root, err := os.MkdirTemp("", "kira-test-home-")
	if err != nil {
		fmt.Fprintln(os.Stderr, "testx: temp home:", err)
		return 1
	}
	for k, v := range vars(root) {
		if err := os.Setenv(k, v); err != nil {
			fmt.Fprintln(os.Stderr, "testx: setenv:", err)
			_ = os.RemoveAll(root)
			return 1
		}
	}
	code := m.Run()
	_ = os.RemoveAll(root)
	return code
}
