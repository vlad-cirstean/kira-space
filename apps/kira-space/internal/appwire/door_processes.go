package appwire

import (
	"sync"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/internal/procroots"
)

// processesDoor counts the block's children in the app's metrics.
type processesDoor struct {
	mu      sync.Mutex
	untrack map[int]func()
}

func (d *processesDoor) Track(p door.Process) {
	d.mu.Lock()
	defer d.mu.Unlock()
	if untrack := d.untrack[p.Pid]; untrack != nil {
		untrack()
		delete(d.untrack, p.Pid)
	}
	if !p.Alive {
		return
	}
	if d.untrack == nil {
		d.untrack = map[int]func(){}
	}
	d.untrack[p.Pid] = procroots.Scripts.Track(p.Pid)
}
