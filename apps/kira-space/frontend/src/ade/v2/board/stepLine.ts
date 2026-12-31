import type { Task } from '../wire';

/** A task's status cell text: the step it is on and its status, '' when none. */
export interface StepLine {
  step: string;
  status: string;
}

export function stepLineOf(task: Task): StepLine {
  return { step: task.step, status: task.status };
}

/** Backend limit (runes) on a task status. */
export const AdeTaskStatusMax = 20;
