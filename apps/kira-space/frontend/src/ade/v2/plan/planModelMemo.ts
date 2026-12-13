import { replaceEqualDeep } from '@tanstack/vue-query';

// Pure caches behind the plan model: a push touching one task leaves other tasks' derived objects
// identical, so Vue skips their render.

/** A model per id, keeping the old object when deeply equal; unlisted ids drop. An incomparable
 * (non-plain) model replaces it: never stale, only unshared. */
export function reuseModels<T>(
  previous: ReadonlyMap<string, T>,
  ids: Iterable<string>,
  build: (id: string) => T | null,
): Map<string, T> {
  const next = new Map<string, T>();
  for (const id of ids) {
    const built = build(id);
    if (built === null) continue;
    const before = previous.get(id);
    next.set(id, before === undefined ? built : replaceEqualDeep(before, built));
  }
  return next;
}
