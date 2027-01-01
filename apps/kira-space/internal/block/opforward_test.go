package block

import (
	"context"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapterhost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
)

type slowOps struct{ got []string }

func (s *slowOps) Started(e door.DbOpStarted) { s.got = append(s.got, "start "+e.OpID) }
func (s *slowOps) Ended(e door.DbOpEnded)     { s.got = append(s.got, "end "+e.OpID) }

// Every event is sent, in order, before stop returns.
func TestForwardOpsSendsQueueInOrderBeforeStopEnds(t *testing.T) {
	host := adapterhost.NewHost(adapters.Deps{}, nil)
	sink := &slowOps{}
	stop := forwardOps(host, nil, sink)
	var want []string
	for range 200 {
		id, _, err := host.RunOp(context.Background(), adapterhost.OpSpec{Kind: "test"},
			func(context.Context, *adapters.OpCtx) (any, error) { return nil, nil })
		if err != nil {
			t.Fatalf("RunOp: %v", err)
		}
		want = append(want, "start "+id, "end "+id)
	}
	stop()
	if len(sink.got) != len(want) {
		t.Fatalf("sent %d events, want %d", len(sink.got), len(want))
	}
	for i := range want {
		if sink.got[i] != want[i] {
			t.Fatalf("event %d = %q, want %q", i, sink.got[i], want[i])
		}
	}
}
