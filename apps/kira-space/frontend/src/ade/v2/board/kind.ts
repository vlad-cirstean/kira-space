import type { Task } from '../wire';

/** A work task; review and parked tasks are not. */
export function isWorkKind(kind: Task['kind']): boolean {
  return kind === 'task';
}
