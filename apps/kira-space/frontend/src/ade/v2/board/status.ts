import type { Task } from '../wire';

/** A task's status line: the newest status event's text ("new" before any) and its waiting line. */
export interface StatusLabel {
  text: string;
  waitingOn: string;
}

export function statusOf(task: Task): StatusLabel {
  return { text: task.status || 'new', waitingOn: task.waitingOn };
}

/** Backend limits (runes) on a hand-edited status and its wait text. */
export const AdeStatusMax = 20;
export const AdeWaitingOnMax = 40;
