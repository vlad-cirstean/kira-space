import type { Task } from '../wire';

/** A task's status cell text: the step it is on and the line it waits on, '' when none. */
export interface StepLine {
  step: string;
  waitingOn: string;
}

export function stepLineOf(task: Task): StepLine {
  return { step: task.step, waitingOn: task.waitingOn };
}

/** Backend limit (runes) on a hand-edited wait text. */
export const AdeWaitingOnMax = 40;
