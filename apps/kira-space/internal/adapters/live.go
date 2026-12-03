package adapters

import "sync"

// live maps connection ID to Adapter, mutex-guarded because goroutines look adapters up concurrently.
var live struct {
	mu       sync.RWMutex
	adapters map[string]Adapter
}

func init() {
	live.adapters = make(map[string]Adapter)
}

// SetLiveAdapter registers connectionID's adapter.
func SetLiveAdapter(connectionID string, adapter Adapter) {
	live.mu.Lock()
	defer live.mu.Unlock()
	live.adapters[connectionID] = adapter
}

// GetLiveAdapter returns connectionID's adapter and whether one is registered.
func GetLiveAdapter(connectionID string) (Adapter, bool) {
	live.mu.RLock()
	defer live.mu.RUnlock()
	a, ok := live.adapters[connectionID]
	return a, ok
}

// DeleteLiveAdapter removes connectionID's entry.
func DeleteLiveAdapter(connectionID string) {
	live.mu.Lock()
	defer live.mu.Unlock()
	delete(live.adapters, connectionID)
}

// DeleteLiveAdapterIf removes connectionID's entry only if it is exactly expected, so a stale teardown
// cannot delete a newer adapter from a concurrent reconnect.
func DeleteLiveAdapterIf(connectionID string, expected Adapter) bool {
	live.mu.Lock()
	defer live.mu.Unlock()
	if live.adapters[connectionID] != expected {
		return false
	}
	delete(live.adapters, connectionID)
	return true
}
