import type { Workflow, WorkflowStep } from '../wire';

// A step with `use` set references a library step; fields that differ from it are its overrides.

/** In the order the inspector lists them. */
const OVERRIDABLE = [
  'name',
  'status',
  'agent',
  'smartScript',
  'params',
  'prompt',
  'command',
  'session',
  'runsOn',
  'outsideRepo',
  'before',
  'timeout',
  'allowedTools',
  'dbMcp',
  'settings',
  'sandbox',
  'review',
  'maxReturns',
  'results',
] as const satisfies readonly (keyof WorkflowStep)[];
export type Overridable = (typeof OVERRIDABLE)[number];

function stable(v: unknown): string {
  return JSON.stringify(v, (_k, x: unknown) =>
    x && typeof x === 'object' && !Array.isArray(x)
      ? Object.fromEntries(Object.entries(x).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0)))
      : x,
  );
}

export function overriddenKeys(step: WorkflowStep, lib: WorkflowStep): Overridable[] {
  return OVERRIDABLE.filter((k) => stable(step[k]) !== stable(lib[k]));
}

export function resetKey(step: WorkflowStep, lib: WorkflowStep, key: Overridable): WorkflowStep {
  return { ...step, [key]: JSON.parse(JSON.stringify(lib[key])) as unknown };
}

/** The id is the library id when the workflow does not hold it yet, else `fresh`. */
export function referenceStep(
  lib: WorkflowStep,
  taken: readonly string[],
  fresh: string,
): WorkflowStep {
  const copy = JSON.parse(JSON.stringify(lib)) as WorkflowStep;
  return {
    ...copy,
    id: taken.includes(lib.id) ? fresh : lib.id,
    skip: false,
    use: lib.id,
    promptExtra: '',
  };
}

/** The extra prompt folds into the prompt. */
export function detachedStep(step: WorkflowStep): WorkflowStep {
  const { use: _use, promptExtra, ...rest } = step;
  const extra = promptExtra?.trim() ?? '';
  const prompt = extra && step.smartScript === '' ? `${step.prompt}\n\n${extra}` : step.prompt;
  return { ...rest, prompt };
}

/** So the step inspector edits it through the workflow draft. */
export function libraryWorkflow(step: WorkflowStep): Workflow {
  return { id: step.id, name: step.name, steps: [step] };
}
