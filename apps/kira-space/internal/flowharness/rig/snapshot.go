package rig

import (
	"io/fs"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"
)

// Snapshot is a byte copy of the app home (database, WAL, shm, config files) at one moment, with
// the permissions of every file and folder.
type Snapshot struct {
	files map[string][]byte
	modes map[string]fs.FileMode
	dirs  []string // parents before children, "." first
}

// TakeSnapshot copies every file under home while the app runs: what a SIGKILL leaves, with no
// checkpoint.
func TakeSnapshot(t testing.TB, home string) *Snapshot {
	t.Helper()
	s := &Snapshot{files: map[string][]byte{}, modes: map[string]fs.FileMode{}}
	err := filepath.WalkDir(home, func(p string, d fs.DirEntry, err error) error {
		if err != nil || !d.IsDir() && !d.Type().IsRegular() {
			return err
		}
		info, err := d.Info()
		if err != nil {
			return err
		}
		rel, _ := filepath.Rel(home, p)
		s.modes[rel] = info.Mode().Perm()
		if d.IsDir() {
			s.dirs = append(s.dirs, rel)
			return nil
		}
		s.files[rel], err = os.ReadFile(p)
		return err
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
	for _, rel := range s.dirs {
		if err := os.MkdirAll(filepath.Join(home, rel), 0o700); err != nil {
			t.Fatal(err)
		}
	}
	for rel, b := range s.files {
		p := filepath.Join(home, rel)
		if err := os.WriteFile(p, b, 0o600); err != nil {
			t.Fatal(err)
		}
		// Chmod, not the create mode: the umask does not apply to it.
		if err := os.Chmod(p, s.modes[rel]); err != nil {
			t.Fatal(err)
		}
	}
	// Children first, so a read-only folder does not block what is in it.
	for _, rel := range slices.Backward(s.dirs) {
		if err := os.Chmod(filepath.Join(home, rel), s.modes[rel]); err != nil {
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
