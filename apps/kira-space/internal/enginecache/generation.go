package enginecache

// generationTracker keeps a monotonic generation per (connectionID, path) target, per connection and one
// global, guarded by Cache.mu. Cache.CurrentGeneration snapshots it before the underlying op is issued;
// StorePageIfCurrent/StoreCountIfCurrent store only if nothing bumped it meanwhile, so a miss racing an
// invalidation, drop or Clear cannot cache a stale result.
type generationTracker struct {
	global int64
	conn   map[string]int64
	target map[string]int64
}

func newGenerationTracker() *generationTracker {
	return &generationTracker{conn: make(map[string]int64), target: make(map[string]int64)}
}

// GenerationSnapshot opaquely captures one (connectionID, path) target's invalidation generation
// at a point in time — comparable with ==, otherwise meaningless outside this package.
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

// bumpTarget invalidates one target (DropTarget, DropPagesOnly, InvalidateAfterMutation). A mutation marks
// counts stale instead of dropping them, so it must bump too: an in-flight Count must not overwrite that
// mark with its pre-mutation result.
func (g *generationTracker) bumpTarget(connectionID, path string) {
	g.target[targetGenKey(connectionID, path)]++
}

// bumpConnection invalidates every target under connectionID at once (DropConnection, including a
// reconnect's own call) — a snapshot taken before this call never matches one taken after it,
// regardless of which specific target it was for; nothing needs to enumerate individual targets.
func (g *generationTracker) bumpConnection(connectionID string) {
	g.conn[connectionID]++
}

// bumpGlobal invalidates every target across every connection (Clear).
func (g *generationTracker) bumpGlobal() {
	g.global++
}
