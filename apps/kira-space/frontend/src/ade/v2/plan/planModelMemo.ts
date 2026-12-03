import { replaceEqualDeep } from '@tanstack/vue-query';
import type { TaskProgress } from '../board/progress';
import type { Task, Workflow } from '../wire';

// Pure caches behind the plan model: a push touching one task leaves other tasks' derived objects
// identical, so Vue skips their render.

interface ProgressEntry {
  workflow: Workflow | null;
  facts: string;
  progress: TaskProgress;
}

export type ProgressCache = WeakMap<Task, ProgressEntry>;

/** A task's progress, reused while the task, its workflow and `facts` are unchanged; runs live on
 * the task, so a run change rebuilds. */
export function cachedProgress(
  cache: ProgressCache,
  task: Task,
  workflow: Workflow | null,
  facts: string,
  build: () => TaskProgress,
): TaskProgress {
  const hit = cache.get(task);
  if (hit && hit.workflow === workflow && hit.facts === facts) return hit.progress;
  const progress = build();
  cache.set(task, { workflow, facts, progress });
  return progress;
}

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
