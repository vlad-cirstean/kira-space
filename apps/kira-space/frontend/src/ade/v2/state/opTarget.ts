import { compareNatural } from '@workbench/behaviour/match';

/** Op target of a retry or resume, shared by every surface so the same run dedupes: the sorted run
 * ids, else task and step. */
export function runsTarget(runIds: readonly string[], taskId: string, stepId: string): string {
  const ids = runIds.filter((r) => r !== '');
  return ids.length > 0 ? [...ids].sort(compareNatural).join('+') : `${taskId}:${stepId}`;
}
