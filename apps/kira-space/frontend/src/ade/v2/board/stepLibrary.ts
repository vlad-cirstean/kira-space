import type { Workflow, WorkflowStep } from '../wire';

/** So the step inspector edits it through the workflow draft. */
export function libraryWorkflow(step: WorkflowStep): Workflow {
  return { id: step.id, name: step.name, steps: [step] };
}
