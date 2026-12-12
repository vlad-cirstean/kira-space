import type { StepResult, Workflow, WorkflowStep } from '../wire';
import { defaultRoute } from './stepResults';

// Pure workflow model; edits return a new workflow. A result has `loop` exactly when it targets
// its own or an earlier step.

const clone = <T>(v: T): T => JSON.parse(JSON.stringify(v)) as T;

const NEXT_RESULT: StepResult = {
  id: 'done',
  ok: true,
  description: '',
  next: 'next',
  loop: false,
};

/** A manual step has one implicit `done` to the next step. */
const resultsOf = (step: WorkflowStep): readonly StepResult[] =>
  step.kind === 'manual' ? [NEXT_RESULT] : step.results;

/** `next` becomes the following step's id, or `end` after the last. */
function expand(steps: WorkflowStep[]): void {
  steps.forEach((s, i) => {
    for (const r of s.results) if (r.next === 'next') r.next = steps[i + 1]?.id ?? 'end';
  });
}

function reclassify(steps: WorkflowStep[]): void {
  const at = new Map(steps.map((s, i) => [s.id, i]));
  steps.forEach((s, i) => {
    for (const r of s.results) {
      const t = at.get(r.next);
      r.loop = t !== undefined && t <= i;
    }
  });
}

/** Back to short form: a route to the following step is `next`. */
function collapse(steps: WorkflowStep[]): void {
  steps.forEach((s, i) => {
    for (const r of s.results) {
      const following = steps[i + 1]?.id;
      if (
        (following !== undefined && r.next === following) ||
        (following === undefined && r.next === 'end')
      )
        r.next = 'next';
    }
  });
}

/** Forward path: `next` chain and forward ids, never a loop. */
function reaches(steps: readonly WorkflowStep[], from: string, to: string): boolean {
  const seen = new Set<string>();
  const walk = (id: string): boolean => {
    if (id === to) return true;
    if (seen.has(id)) return false;
    seen.add(id);
    const i = steps.findIndex((s) => s.id === id);
    const s = steps[i];
    if (!s) return false;
    return resultsOf(s).some((r) => {
      if (r.loop || r.next === 'end' || r.next === 'stop') return false;
      const t = r.next === 'next' ? steps[i + 1]?.id : r.next;
      return t !== undefined && walk(t);
    });
  };
  return walk(from);
}

/** First stays the start, the rest follow a stable topological order, so a forward route points
 * later; loops re-derive. */
function normalizeOrder(steps: readonly WorkflowStep[]): WorkflowStep[] {
  const out = clone([...steps]);
  expand(out);
  const start = out[0];
  if (!start) return out;
  const ids = new Set(out.map((s) => s.id));
  const incoming = new Map<string, Set<string>>(out.map((s) => [s.id, new Set()]));
  for (const s of out)
    for (const r of s.results)
      if (!r.loop && ids.has(r.next) && r.next !== start.id && r.next !== s.id)
        incoming.get(r.next)?.add(s.id);
  const order: WorkflowStep[] = [start];
  const done = new Set([start.id]);
  const rest = out.slice(1);
  while (rest.length > 0) {
    const k = rest.findIndex((s) => [...(incoming.get(s.id) ?? [])].every((p) => done.has(p)));
    const [pick] = rest.splice(Math.max(k, 0), 1) as [WorkflowStep];
    order.push(pick);
    done.add(pick.id);
  }
  reclassify(order);
  collapse(order);
  return order;
}

function mapSteps(wf: Workflow, f: (steps: WorkflowStep[]) => WorkflowStep[]): Workflow {
  return { ...wf, steps: f(clone(wf.steps)) };
}

/** A target the step already leads back to makes a loop; any other earlier target moves after
 * the source. */
export function setRoute(wf: Workflow, stepId: string, resultId: string, target: string): Workflow {
  return mapSteps(wf, (steps) => {
    const step = steps.find((s) => s.id === stepId);
    const r = step?.results.find((x) => x.id === resultId);
    if (!step || !r) return steps;
    const si = steps.indexOf(step);
    const ti = steps.findIndex((s) => s.id === target);
    r.next = target;
    r.loop = ti >= 0 && ti <= si && (ti === si || reaches(steps, target, stepId));
    return normalizeOrder(steps);
  });
}

function freeResultId(results: readonly StepResult[]): string {
  const taken = new Set(results.map((r) => r.id));
  let n = results.length + 1;
  while (taken.has(`result-${n}`)) n += 1;
  return `result-${n}`;
}

export function addResult(wf: Workflow, stepId: string): Workflow {
  return mapSteps(wf, (steps) => {
    const step = steps.find((s) => s.id === stepId);
    if (step && step.results.length < 12)
      step.results.push({
        id: freeResultId(step.results),
        ok: true,
        description: '',
        next: 'next',
        loop: false,
      });
    return steps;
  });
}

export function removeResult(wf: Workflow, stepId: string, resultId: string): Workflow {
  return mapSteps(wf, (steps) => {
    const step = steps.find((s) => s.id === stepId);
    if (step && step.results.length > 1)
      step.results = step.results.filter((r) => r.id !== resultId);
    return steps;
  });
}

export function patchResult(
  wf: Workflow,
  stepId: string,
  resultId: string,
  patch: Partial<Pick<StepResult, 'id' | 'ok' | 'description'>>,
): Workflow {
  return mapSteps(wf, (steps) => {
    const r = steps.find((s) => s.id === stepId)?.results.find((x) => x.id === resultId);
    if (!r) return steps;
    Object.assign(r, patch);
    if (patch.ok !== undefined && r.next === defaultRoute(!patch.ok))
      r.next = defaultRoute(patch.ok);
    return steps;
  });
}
