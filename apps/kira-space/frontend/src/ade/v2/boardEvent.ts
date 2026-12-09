import type { QueryClient } from '@tanstack/vue-query';
import type { BoardChangedEvent } from './wire';

/** A board push with every field settled: `refs` true, `taskIds` null (all) unless the payload says
 * otherwise. */
export interface BoardChange {
  refs: boolean;
  taskIds: string[] | null;
  history: boolean;
}

/** Reads a push payload; none, unknown shape or empty `taskIds` means everything changed. */
export function normalizeBoardEvent(raw: BoardChangedEvent | null | undefined): BoardChange {
  return {
    refs: raw?.refs !== false,
    history: raw?.history !== false,
    taskIds: Array.isArray(raw?.taskIds) && raw.taskIds.length > 0 ? raw.taskIds : null,
  };
}

/** Invalidates a per-task query family (`[...prefix, taskId, ...]`): pushed tasks only, else the
 * whole family. */
export function invalidateTaskFamily(
  queryClient: QueryClient,
  prefix: readonly unknown[],
  change: BoardChange,
): void {
  if (change.taskIds === null) {
    void queryClient.invalidateQueries({ queryKey: prefix });
    return;
  }
  for (const taskId of change.taskIds) {
    void queryClient.invalidateQueries({ queryKey: [...prefix, taskId] });
  }
}
