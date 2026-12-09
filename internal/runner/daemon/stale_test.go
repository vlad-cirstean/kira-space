package daemon

import (
	"os/exec"
	"syscall"
	"testing"
	"time"
)

// Pdeathsig kills the leader only; forked members stay alive and killStale must end them.
func TestKillStaleLeaderGone(t *testing.T) {
	cmd := exec.Command("sh", "-c", "sleep 600 & exit 0")
	cmd.SysProcAttr = &syscall.SysProcAttr{Setsid: true}
	if err := cmd.Run(); err != nil {
		t.Fatal(err)
	}
	pgid := cmd.Process.Pid
	t.Cleanup(func() { _ = syscall.Kill(-pgid, syscall.SIGKILL) })
	if err := syscall.Kill(-pgid, 0); err != nil {
		t.Fatalf("member of group %d not alive: %v", pgid, err)
	}
	killStale(meta{Pid: pgid, StartMs: 1})
	deadline := time.Now().Add(10 * time.Second)
	for syscall.Kill(-pgid, 0) == nil {
		if time.Now().After(deadline) {
			t.Fatalf("group %d survived killStale", pgid)
		}
		time.Sleep(10 * time.Millisecond)
	}
}
