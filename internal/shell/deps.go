package shell

import "github.com/kirathecat/kira-studio/internal/appstorage"

// Signaller is the subset of *appevent.Events the quit and close-flush handshakes call; each app's
// bridge.Events embeds it, so app wiring passes it unadapted.
type Signaller interface {
	Broadcast(channel string)
	SignalTo(windowKey, channel string)
}

// WindowBounds aliases appstorage.WindowBounds, so this package never imports a per-app storage
// package and values cross with no conversion.
type WindowBounds = appstorage.WindowBounds

type WindowRecord = appstorage.WindowRecord

type WindowStore interface {
	SetBounds(key string, b WindowBounds) error
}
