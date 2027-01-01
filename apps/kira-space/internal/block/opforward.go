package block

import (
	"log/slog"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapterhost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door/out"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
)

// opStopWait bounds the wait for queued op events, so quit never hangs.
const opStopWait = 2 * time.Second

// forwardOps tells the core of every database op, in order, naming its connection. stop sends what
// is queued, then returns.
func forwardOps(host *adapterhost.Host, conns *repos.ConnectionsRepo, sink out.DbOps) (stop func()) {
	events, unsubscribe := host.Subscribe()
	done := make(chan struct{})
	go func() {
		defer close(done)
		for e := range events {
			if e.Ended != nil {
				sink.Ended(*e.Ended)
				continue
			}
			s := *e.Started
			if s.ConnectionID != nil {
				if c, err := conns.Get(*s.ConnectionID); err == nil && c != nil {
					s.ConnectionName = c.Name
				}
			}
			sink.Started(s)
		}
	}()
	return func() {
		unsubscribe()
		select {
		case <-done:
		case <-time.After(opStopWait):
			slog.Warn("db op events were not all sent", "scope", "oplog")
		}
	}
}
