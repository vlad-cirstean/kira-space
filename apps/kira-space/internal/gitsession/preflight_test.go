package gitsession

import (
	"context"
	"errors"
	"os"
	"path/filepath"
	"testing"
)

func initPreflightTestRepo(t *testing.T) string {
	t.Helper()
	dir := t.TempDir()
	runGitQ(t, dir, "init", "-q", "-b", "main")
	if err := os.WriteFile(filepath.Join(dir, "a.txt"), []byte("one\n"), 0o644); err != nil {
		t.Fatalf("write: %v", err)
	}
	runGitQ(t, dir, "add", "a.txt")
	runGitQ(t, dir, "commit", "-q", "-m", "base")
	return dir
}

func assertNoCanary(t *testing.T, dir string) {
	t.Helper()
	if _, err := os.Stat(filepath.Join(dir, "canary")); !os.IsNotExist(err) {
		t.Fatalf("canary file exists (or Stat errored unexpectedly): %v", err)
	}
}

func TestPreflightCheckoutRejectsFlagLikeTarget(t *testing.T) {
	skipWithoutGitQueries(t)
	dir := initPreflightTestRepo(t)
	entry := newQueriesTestEntry(t, dir)

	_, err := entry.PreflightCheckout(context.Background(), "--output=canary", "switch")
	if err == nil {
		t.Fatal("PreflightCheckout: expected an error for a flag-like target, got nil")
	}
	if !errors.Is(err, ErrInvalidOpArg) {
		t.Fatalf("PreflightCheckout: expected ErrInvalidOpArg, got: %v", err)
	}
	assertNoCanary(t, dir)
}
