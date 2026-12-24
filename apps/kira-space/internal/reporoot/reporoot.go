// Package reporoot finds the repository root for tests that read or write files in the tree.
package reporoot

import (
	"os"
	"path/filepath"
	"testing"
)

// Dir is the nearest directory holding go.mod, at or above the test's working directory.
func Dir(t testing.TB) string {
	t.Helper()
	dir, err := os.Getwd()
	if err != nil {
		t.Fatal(err)
	}
	for {
		if _, err := os.Stat(filepath.Join(dir, "go.mod")); err == nil {
			return dir
		}
		up := filepath.Dir(dir)
		if up == dir {
			t.Fatal("no go.mod above the working directory")
		}
		dir = up
	}
}
