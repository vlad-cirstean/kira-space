package shell

import (
	"log/slog"
	"time"
)

const boundsDebounce = 300 * time.Millisecond

// PersistBounds writes key's bounds to store, debounced, each time changed is called; read runs at
// write time. cancel drops a pending write.
func PersistBounds(store WindowStore, key string, read func() WindowBounds) (changed, cancel func()) {
	db := newDebouncer(boundsDebounce)
	persist := func() {
		if err := store.SetBounds(key, read()); err != nil {
			slog.Warn("persist window bounds failed", "scope", "window", "key", key, "err", err)
		}
	}
	return func() { db.trigger(persist) }, db.cancel
}
