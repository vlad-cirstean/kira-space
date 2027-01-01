package dbmcpflow

import (
	"context"
	"encoding/json"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/appevent"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/oplog"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
)

// opEvent is an op's start or end as the flows read it, plus which of the two it is.
type opEvent struct {
	Topic      string
	OpID       string
	Kind       string
	Source     string
	Status     string
	StartedAt  string
	DurationMs int
	Command    *string
	Error      *string
}

// watchOps reads the operation log's events and feeds each op's start and end to pick, in arrival
// order, until stop. start is the op's start, zero when none was seen; pick keeps what it returns
// true for.
func watchOps[T any](f *fixture, pick func(e, start opEvent) (T, bool)) (get func() []T, stop func()) {
	mark, end := f.app.Events.Mark(), -1
	// A call's answer comes after the events the backend sent before it.
	barrier := func() { _, _ = f.app.W.Ops.Recent(bridge.OpsRecentArgs{Limit: 1}) }
	get = func() []T {
		if end < 0 {
			barrier()
		}
		events := f.app.Events.Since(mark, appevent.ChannelOpUpdate)
		starts, ended := map[string]opEvent{}, map[string]bool{}
		var got []T
		for _, ev := range events {
			if end >= 0 && ev.Seq >= end {
				break
			}
			var r oplog.Record
			raw, _ := ev.Data.(json.RawMessage)
			_ = json.Unmarshal(raw, &r)
			p := opEvent{
				OpID: r.ID, Kind: r.Kind, Source: r.Source, Status: r.Status, StartedAt: r.StartedAt,
				Command: r.Command, Error: r.Error,
			}
			if r.DurationMs != nil {
				p.DurationMs = *r.DurationMs
			}
			_, started := starts[r.ID]
			switch {
			case r.Status == oplog.StatusRunning && !started:
				p.Topic = oplog.DbEventOpStart
				starts[r.ID] = p
			case r.Status != oplog.StatusRunning && !ended[r.ID]:
				p.Topic = oplog.DbEventOpEnd
				ended[r.ID] = true
			default:
				continue
			}
			if v, ok := pick(p, starts[r.ID]); ok {
				got = append(got, v)
			}
		}
		return got
	}
	stop = func() {
		barrier()
		end = f.app.Events.Mark()
	}
	return get, stop
}

// operations is what is running, and whether connID's read lane is open.
func (f *fixture) operations(t *testing.T, connID string) testseam.OperationsResult {
	t.Helper()
	got, err := f.app.Test.Operations(context.Background(), testseam.OperationsArgs{ConnectionID: connID})
	if err != nil {
		t.Fatal(err)
	}
	return got
}

func (f *fixture) readLaneOpen(t *testing.T, connID string) bool {
	t.Helper()
	return f.operations(t, connID).ReadLaneOpen
}

// cancelOperation cancels as the app's own panel cannot: it reports whether the op was found.
func (f *fixture) cancelOperation(t *testing.T, opID string) (bool, error) {
	t.Helper()
	got, err := f.app.Test.CancelOperation(context.Background(), testseam.CancelOperationArgs{OpID: opID})
	return got.Found, err
}
