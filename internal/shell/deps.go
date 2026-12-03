package shell

import "github.com/kirathecat/kira-studio/internal/appstorage"

// Config is the one per-app string this package's window/menu building needs — P103 Part 3's own
// seam replacing the two hardcoded "Kira Studio" literals window.go/menu.go used to carry.
type Config struct {
	AppName     string // menu title
	WindowTitle string // "Kira Studio" / "Kira Space" — window.go's one divergent line
}

// Signaller is the subset of *appevent.Events the quit and close-flush handshakes actually call —
// both apps' own bridge.Events satisfies it (by embedding *appevent.Events), so main.go passes its
// existing *bridge.Events straight through with no adapter.
type Signaller interface {
	Broadcast(channel string)
	SignalTo(windowKey, channel string)
}

// A plain alias of appstorage.WindowBounds (field-for-field identical to begin with), so this
// package still never imports a per-app storage package, and every WindowBounds value crosses this
// boundary with no conversion at all.
type WindowBounds = appstorage.WindowBounds

// A plain alias of appstorage.WindowRecord, same reasoning as WindowBounds above.
type WindowRecord = appstorage.WindowRecord

// WindowRepo (openwindow.go) widens this to the full set OpenWindow/OpenNewWindow/ReopenWindows
// need.
type WindowStore interface {
	SetBounds(key string, b WindowBounds) error
}
