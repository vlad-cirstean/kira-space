package testsupport

import (
	"strings"
	"sync"
	"testing"
)

// fixture memoizes one container per test binary: started on first get(), stopped from TestMain,
// never t.Cleanup (~8s became ~50s).
type fixture[T any] struct {
	mu  sync.Mutex
	val *T
	err error
	// reset restores the seeded state when a top-level test reruns (`-count>1`); nil means none.
	reset func(*T) error
	seen  map[string]*testing.T
}

// rerun reports whether t is a top-level test already run under another *testing.T, i.e. a later
// `-count` iteration.
func (f *fixture[T]) rerun(t *testing.T) bool {
	if f.reset == nil || strings.Contains(t.Name(), "/") {
		return false
	}
	f.mu.Lock()
	defer f.mu.Unlock()
	if f.seen == nil {
		f.seen = map[string]*testing.T{}
	}
	prev, ok := f.seen[t.Name()]
	f.seen[t.Name()] = t
	return ok && prev != t
}

// get returns the memoized value, calling start() once; a failure is remembered, not retried.
func (f *fixture[T]) get(start func() (*T, error)) (*T, error) {
	f.mu.Lock()
	defer f.mu.Unlock()
	if f.val != nil {
		return f.val, nil
	}
	if f.err != nil {
		return nil, f.err
	}
	val, err := start()
	if err != nil {
		f.err = err
		return nil, err
	}
	f.val = val
	return val, nil
}

// start is every Start<X>'s body: skip without Docker, memoize via get, fail on error; label names
// the failure.
func (f *fixture[T]) start(t *testing.T, label string, startFn func() (*T, error)) *T {
	t.Helper()
	if !IsDockerAvailable() {
		t.Skip(DockerUnavailableMessage)
	}
	val, err := f.get(startFn)
	if err != nil {
		t.Fatalf("%s: %v", label, err)
	}
	if f.rerun(t) {
		if err := f.reset(val); err != nil {
			t.Fatalf("%s reset: %v", label, err)
		}
	}
	return val
}

// stop terminates the memoized value, if any, and clears the fixture so a later get() restarts.
func (f *fixture[T]) stop(terminate func(*T)) {
	f.mu.Lock()
	val := f.val
	f.val = nil
	f.err = nil
	f.seen = nil
	f.mu.Unlock()
	if val != nil {
		terminate(val)
	}
}
