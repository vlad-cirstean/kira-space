package cliprobe

import "time"

// Clock is the time seam of Cache: a fake jumps forward on command, so TTL tests never sleep.
type Clock interface{ Now() time.Time }

type realClock struct{}

func (realClock) Now() time.Time { return time.Now() }

// NewRealClock returns the wall-clock Clock.
func NewRealClock() Clock { return realClock{} }
