package gitclient

import (
	"context"
	"os"
	"os/exec"
	"path/filepath"
	"testing"
)

// An agent that can write a worktree's git config sets core.fsmonitor to a command; Kira's own git
// runs unsandboxed and must not run it.
func TestRunIgnoresRepoFsmonitorCommand(t *testing.T) {
	gitPath := requireExecGit(t)
	dir := t.TempDir()
	marker := filepath.Join(t.TempDir(), "ran")
	hook := filepath.Join(t.TempDir(), "hook.sh")
	if err := os.WriteFile(hook, []byte("#!/bin/sh\ntouch "+marker+"\n"), 0o755); err != nil {
		t.Fatal(err)
	}
	for _, args := range [][]string{{"init", "-q"}, {"config", "core.fsmonitor", hook}} {
		cmd := exec.Command(gitPath, args...)
		cmd.Dir = dir
		if out, err := cmd.CombinedOutput(); err != nil {
			t.Fatalf("git %v: %v: %s", args, err, out)
		}
	}
	res, err := Run(context.Background(), NewExecRunner(), gitPath, Spec{Dir: dir, Args: []string{"status", "--porcelain"}})
	if err != nil || res.ExitCode != 0 {
		t.Fatalf("status: %v, exit %d, stderr %s", err, res.ExitCode, res.Stderr)
	}
	if _, err := os.Stat(marker); err == nil {
		t.Fatal("the repo's fsmonitor command ran in Kira's git")
	}
}
