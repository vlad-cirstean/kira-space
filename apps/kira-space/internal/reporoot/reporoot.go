// Package reporoot finds the repository root for tests that read or write files in the tree.
package reporoot

import (
	"os"
	"path/filepath"
	"testing"

	"github.com/kirathecat/kira-studio/internal/fileservice"
)

// Dir is the nearest directory holding go.mod, at or above the test's working directory.
func Dir(t testing.TB) string {
	t.Helper()
	dir, err := os.Getwd()
	if err != nil {
		t.Fatal(err)
	}
	for {
		if ok, err := fileservice.Host().Exists(filepath.Join(dir, "go.mod")); err == nil && ok {
			return dir
		}
		up := filepath.Dir(dir)
		if up == dir {
			t.Fatal("no go.mod above the working directory")
		}
		dir = up
	}
}
