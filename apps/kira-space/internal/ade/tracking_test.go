package ade

import (
	"testing"
	"time"
)

// A shell tool that never reports its end must not keep its task the worktree author for good.
func TestStrongTasksBoundsRunningShell(t *testing.T) {
	b := &TaskBoard{}
	b.passive.init()
	b.passive.activity["repo"] = map[string]shellActivity{
		"fresh": {running: true, at: time.Now()},
		"dead":  {running: true, at: time.Now().Add(-runningMax - time.Second)},
		"ended": {at: time.Now().Add(-strongWindow - time.Second)},
	}
	got := b.strongTasks("repo")
	if len(got) != 1 || got[0] != "fresh" {
		t.Fatalf("strongTasks = %v, want only fresh", got)
	}
}
