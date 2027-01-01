package appwire

import (
	"encoding/json"
	"log/slog"
	"sync"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
)

// dbOpsDoor turns the block's op notices into operation log rows. Nothing runs until the first one.
type dbOpsDoor struct {
	w *Wired

	mu      sync.Mutex
	events  chan oplog.DbEvent
	source  *oplog.DbSource
	stopped bool
}

// Subscribe implements oplog.DbEventSource.
func (d *dbOpsDoor) Subscribe() (<-chan oplog.DbEvent, func()) {
	events := d.events
	return events, func() { close(events) }
}

func (d *dbOpsDoor) Started(s door.DbOpStarted) { d.send(oplog.DbEventOpStart, s) }

func (d *dbOpsDoor) Ended(e door.DbOpEnded) { d.send(oplog.DbEventOpEnd, e) }

func (d *dbOpsDoor) send(topic string, v any) {
	payload, err := json.Marshal(v)
	if err != nil {
		slog.Warn("db op notice", "scope", "oplog", "err", err)
		return
	}
	d.mu.Lock()
	defer d.mu.Unlock()
	if d.stopped {
		return
	}
	if d.source == nil {
		d.events = make(chan oplog.DbEvent, 64)
		d.source = d.w.newDbSource(d)
		d.source.Start()
	}
	// Under mu, so notices keep their order.
	d.events <- oplog.DbEvent{Topic: topic, Payload: payload}
}

func (d *dbOpsDoor) stop() {
	d.mu.Lock()
	defer d.mu.Unlock()
	d.stopped = true
	if d.source != nil {
		d.source.Stop()
	}
}
