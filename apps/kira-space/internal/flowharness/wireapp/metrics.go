package wireapp

import (
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/metrics"
)

// WaitMetrics blocks until a kira:app:metrics sample after mark satisfies pred and returns it.
func (a *App) WaitMetrics(t testing.TB, mark int, pred func(metrics.Sample) bool, timeout time.Duration) metrics.Sample {
	t.Helper()
	return rig.WaitMetrics(t, a.Events, mark, pred, timeout)
}

// CheckMetricsTotals fails unless top-level memory and process count equal App + Agents + Scripts.
func CheckMetricsTotals(t testing.TB, s metrics.Sample) {
	t.Helper()
	rig.CheckMetricsTotals(t, s)
}
