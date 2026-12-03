package enginecache

// generationTracker keeps monotonic generations per target, connection and globally, under
// Cache.mu; Store*IfCurrent writes only if unbumped since CurrentGeneration.
type generationTracker struct {
	global int64
	conn   map[string]int64
	target map[string]int64
}

func newGenerationTracker() *generationTracker {
	return &generationTracker{conn: make(map[string]int64), target: make(map[string]int64)}
}

// GenerationSnapshot captures one target's invalidation generation; compare with ==, meaningless
// outside this package.
type GenerationSnapshot struct {
	global, conn, target int64
}

func targetGenKey(connectionID, path string) string { return connectionID + "\x00" + path }

func (g *generationTracker) snapshot(connectionID, path string) GenerationSnapshot {
	return GenerationSnapshot{
		global: g.global,
		conn:   g.conn[connectionID],
		target: g.target[targetGenKey(connectionID, path)],
	}
}

// bumpTarget invalidates one target. A mutation marks counts stale, so it bumps too: an in-flight
// Count must not overwrite that mark.
func (g *generationTracker) bumpTarget(connectionID, path string) {
	g.target[targetGenKey(connectionID, path)]++
}

// bumpConnection invalidates every target under connectionID at once (including reconnects),
// without enumerating them.
func (g *generationTracker) bumpConnection(connectionID string) {
	g.conn[connectionID]++
}

// bumpGlobal invalidates every target across every connection (Clear).
func (g *generationTracker) bumpGlobal() {
	g.global++
}
