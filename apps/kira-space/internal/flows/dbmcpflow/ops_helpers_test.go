package dbmcpflow

import (
	"encoding/json"
	"sync"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
)

// opEvent is the op:start / op:end payload fields the flows read, plus the event topic.
type opEvent struct {
	Topic      string  `json:"-"`
	OpID       string  `json:"opId"`
	Kind       string  `json:"kind"`
	Source     string  `json:"source"`
	Status     string  `json:"status"`
	StartedAt  string  `json:"startedAt"`
	DurationMs int     `json:"durationMs"`
	Command    *string `json:"command"`
	Error      *string `json:"error"`
}

// watchOps feeds every op:start and op:end to pick, in arrival order, until stop. start is the
// latest op:start seen for the event's op, zero when none; pick keeps what it returns true for.
func watchOps[T any](f *fixture, pick func(e, start opEvent) (T, bool)) (get func() []T, stop func()) {
	events, unsub := f.app.W.Router.Host().Subscribe()
	var mu sync.Mutex
	starts := map[string]opEvent{}
	var got []T
	done := make(chan struct{})
	go func() {
		defer close(done)
		for e := range events {
			if e.Topic != oplog.DbEventOpStart && e.Topic != oplog.DbEventOpEnd {
				continue
			}
			var p opEvent
			_ = json.Unmarshal(e.Payload, &p)
			p.Topic = e.Topic
			mu.Lock()
			if e.Topic == oplog.DbEventOpStart {
				starts[p.OpID] = p
			}
			if v, ok := pick(p, starts[p.OpID]); ok {
				got = append(got, v)
			}
			mu.Unlock()
		}
	}()
	return func() []T {
			mu.Lock()
			defer mu.Unlock()
			return append([]T(nil), got...)
		}, func() {
			unsub()
			<-done
		}
}
