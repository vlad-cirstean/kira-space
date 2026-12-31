package rig

import (
	"io/fs"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

// Snapshot is a byte copy of the app home (database, WAL, shm, config files) at one moment.
type Snapshot struct{ files map[string][]byte }

// TakeSnapshot copies every file under home while the app runs: what a SIGKILL leaves, with no
// checkpoint.
func TakeSnapshot(t testing.TB, home string) *Snapshot {
	t.Helper()
	s := &Snapshot{files: map[string][]byte{}}
	err := filepath.WalkDir(home, func(p string, d fs.DirEntry, err error) error {
		if err != nil || d.IsDir() || !d.Type().IsRegular() {
			return err
		}
		b, err := os.ReadFile(p)
		if err != nil {
			return err
		}
		rel, _ := filepath.Rel(home, p)
		s.files[rel] = b
		return nil
	})
	if err != nil {
		t.Fatalf("snapshot: %v", err)
	}
	return s
}

// Restore replaces home with the snapshot's files.
func (s *Snapshot) Restore(t testing.TB, home string) {
	t.Helper()
	if err := os.RemoveAll(home); err != nil {
		t.Fatalf("crash: %v", err)
	}
	for rel, b := range s.files {
		p := filepath.Join(home, rel)
		if err := os.MkdirAll(filepath.Dir(p), 0o755); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(p, b, 0o644); err != nil {
			t.Fatal(err)
		}
	}
}

// Has reports whether the snapshot holds a non-empty file whose path ends in suffix.
func (s *Snapshot) Has(suffix string) bool {
	for rel, b := range s.files {
		if len(b) > 0 && strings.HasSuffix(rel, suffix) {
			return true
		}
	}
	return false
}
