package main

import (
	"errors"
	"os/exec"
	"path/filepath"
	"testing"

	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

func TestNormalBuildHasNoTestService(t *testing.T) {
	program := filepath.Join(t.TempDir(), "kira-data")
	if out, err := exec.Command("go", "build", "-o", program, ".").CombinedOutput(); err != nil {
		t.Fatalf("build kira-data: %v\n%s", err, out)
	}
	// The mode variable means nothing to a built program.
	r := startProgram(t, program, realBlockMode, false)
	if err := r.startHome(keyed(t.TempDir())); err != nil {
		t.Fatalf("Start: %v\n%s", err, r.stderr)
	}
	err := r.call("Test.SyncApiFiles", nil)
	var ie *ipcerr.Error
	if !errors.As(err, &ie) || ie.Code != "E_UNKNOWN_METHOD" {
		t.Fatalf("SyncApiFiles on a normal build: %v", err)
	}
}
