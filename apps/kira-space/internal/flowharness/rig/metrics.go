package rig

import (
	"encoding/json"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/internal/appevent"
	"github.com/kirathecat/kira-studio/internal/flowtest"
)

// WaitMetrics blocks until a kira:app:metrics sample after mark satisfies pred and returns it. S
// is the sample type of the harness that asks.
func WaitMetrics[S any](t testing.TB, events *flowtest.Events, mark int, pred func(S) bool, timeout time.Duration) S {
	t.Helper()
	decode := func(ev flowtest.Event) S {
		var s S
		ev.Decode(t, &s)
		return s
	}
	ev := events.WaitAfter(t, mark, appevent.ChannelAppMetrics, func(ev flowtest.Event) bool { return pred(decode(ev)) }, timeout)
	return decode(ev)
}

// CheckMetricsTotals fails unless top-level memory and process count equal App + Agents + Scripts.
// sample is either harness's metrics sample.
func CheckMetricsTotals(t testing.TB, sample any) {
	t.Helper()
	type usage struct{ MemoryBytes, ProcessCount uint64 }
	var s struct {
		usage
		App, Agents, Scripts usage
	}
	raw, err := json.Marshal(sample)
	if err == nil {
		err = json.Unmarshal(raw, &s)
	}
	if err != nil {
		t.Fatalf("metrics sample: %v", err)
	}
	if s.MemoryBytes != s.App.MemoryBytes+s.Agents.MemoryBytes+s.Scripts.MemoryBytes ||
		s.ProcessCount != s.App.ProcessCount+s.Agents.ProcessCount+s.Scripts.ProcessCount {
		t.Fatalf("totals are not App + Agents + Scripts: %+v", sample)
	}
}
