import type { Branch, Task } from '../wire';
import { isWorkKind } from './kind';
import type { TaskProgress } from './progress';

/** A task's status line: the newest status event's text ("new" before any) and its waiting line. */
export interface StatusLabel {
  text: string;
  waitingOn: string;
}

export function statusOf(task: Task): StatusLabel {
  return { text: task.status || 'new', waitingOn: task.waitingOn };
}

/** Not a status: it shows beside the status. */
export function blocked(task: Task, progress: TaskProgress, branches: readonly Branch[]): boolean {
  if (!isWorkKind(task.kind) || !progress.hasWorkflow || progress.finished) return false;
  return progress.bad || branches.some((b) => b.setup?.state === 'failed');
}

/** Backend limits (runes) on a hand-edited status and its wait text. */
export const AdeStatusMax = 20;
export const AdeWaitingOnMax = 40;
