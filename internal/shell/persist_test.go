package shell_test

import (
	"sync"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/internal/shell"
	"github.com/kirathecat/kira-studio/internal/testx"
)

type fakeWindowStore struct {
	mu     sync.Mutex
	bounds map[string]shell.WindowBounds
}

func newFakeWindowStore() *fakeWindowStore {
	return &fakeWindowStore{bounds: map[string]shell.WindowBounds{}}
}

func (f *fakeWindowStore) SetBounds(key string, b shell.WindowBounds) error {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.bounds[key] = b
	return nil
}

func (f *fakeWindowStore) boundsOf(key string) (shell.WindowBounds, bool) {
	f.mu.Lock()
	defer f.mu.Unlock()
	b, ok := f.bounds[key]
	return b, ok
}

var sentinelBounds = shell.WindowBounds{X: 111, Y: 222, Width: 333, Height: 444}

// TestPersistBounds: a change is written after the debounce; cancel drops a pending write, so none
// reaches a store closed at shutdown.
func TestPersistBounds(t *testing.T) {
	windows := newFakeWindowStore()
	read := func() shell.WindowBounds { return sentinelBounds }

	changed, cancel := shell.PersistBounds(windows, "dropped", read)
	changed()
	cancel()
	kept, _ := shell.PersistBounds(windows, "written", read)
	kept()

	testx.WaitUntil(t, 10*time.Second, func() bool {
		_, ok := windows.boundsOf("written")
		return ok
	})
	if got, ok := windows.boundsOf("dropped"); ok {
		t.Fatalf("a cancelled write ran: %+v", got)
	}
}
