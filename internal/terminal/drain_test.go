//go:build linux || darwin

package terminal

import (
	"strings"
	"testing"
	"time"
)

// A consumer slower than the exit grace must still get everything the shell wrote.
func TestSlowConsumerKeepsExitedShellOutput(t *testing.T) {
	col := &collector{}
	r := NewRegistry()
	sess, err := r.Open(OpenParams{
		ID: "slow-consumer", WindowKey: "w", Cwd: t.TempDir(), Cols: 80, Rows: 24,
		Command: "seq 1 3000; echo END-$((1+1))",
		OnData: func(b []byte) {
			time.Sleep(3 * exitDrain / 2)
			col.onData(b)
		},
		OnExit: col.onExit,
	})
	if err != nil {
		t.Fatalf("Open: %v", err)
	}
	select {
	case <-sess.done:
	case <-time.After(30 * time.Second):
		sess.Close()
		t.Fatal("session did not end")
	}
	if got := col.text(); !strings.Contains(got, "END-2") {
		t.Fatalf("lost output: %d bytes, tail %q", len(got), got[max(0, len(got)-80):])
	}
}
