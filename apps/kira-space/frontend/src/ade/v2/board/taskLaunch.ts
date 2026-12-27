import type { Task } from '../wire';

/** A task's orchestrator can be started while it is off. */
export function orchestratorStartable(task: Pick<Task, 'orchestrator'>): boolean {
  return task.orchestrator.state === 'off';
}
