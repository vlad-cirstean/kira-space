//go:build race

package dbmcpflow

import "time"

// The race detector slows pure-Go SQLite over 10x (8M-row CTE: about 2 min), so queueHoldCTE and
// slowRows shrink.
const (
	clientTimeout = 5 * time.Minute
	queueHoldCTE  = 1_000_000
	slowRows      = 250_000 // the throttle test's slow query, about 1 s without the detector
)
