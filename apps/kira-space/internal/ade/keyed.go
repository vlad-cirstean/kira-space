package ade

import "sync"

// keyedMus hands out one mutex per key, created on first use.
type keyedMus struct {
	mu sync.Mutex
	by map[string]*sync.Mutex
}

func (k *keyedMus) get(key string) *sync.Mutex {
	k.mu.Lock()
	defer k.mu.Unlock()
	m, ok := k.by[key]
	if !ok {
		m = &sync.Mutex{}
		if k.by == nil {
			k.by = map[string]*sync.Mutex{}
		}
		k.by[key] = m
	}
	return m
}

func (k *keyedMus) drop(key string) {
	k.mu.Lock()
	delete(k.by, key)
	k.mu.Unlock()
}

// collector gathers one value per key from concurrent workers.
type collector[V any] struct {
	mu sync.Mutex
	by map[string]V
}

func (c *collector[V]) put(key string, v V) {
	c.mu.Lock()
	defer c.mu.Unlock()
	if c.by == nil {
		c.by = map[string]V{}
	}
	c.by[key] = v
}

// all returns the gathered values; call it after the workers finish.
func (c *collector[V]) all() map[string]V {
	if c.by == nil {
		return map[string]V{}
	}
	return c.by
}
