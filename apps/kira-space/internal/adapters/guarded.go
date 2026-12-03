package adapters

import "sync"

// Guarded holds a value behind a mutex. Load copies out; Update applies fn in place. fn must not do I/O.
type Guarded[T any] struct {
	mu sync.Mutex
	v  T
}

// Load returns a copy of the current value.
func (g *Guarded[T]) Load() T {
	g.mu.Lock()
	defer g.mu.Unlock()
	return g.v
}

// Update applies fn to the guarded value under the lock.
func (g *Guarded[T]) Update(fn func(*T)) {
	g.mu.Lock()
	fn(&g.v)
	g.mu.Unlock()
}

// View runs fn under the lock. Needed when T holds a map or slice mutated in place by Update. fn must not do I/O.
func (g *Guarded[T]) View(fn func(T)) {
	g.mu.Lock()
	fn(g.v)
	g.mu.Unlock()
}
